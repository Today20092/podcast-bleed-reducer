# /// script
# requires-python = ">=3.11,<3.14"
# dependencies = ["numpy>=2", "onnx==1.19.1"]
# ///
"""Split the 16 kHz branch of assets/silero_vad.onnx into two models.

The encoder looks at one frame at a time, so frames can run in batches on every core. The
decoder holds the LSTM that carries state from frame to frame, so it runs each track in order.
The weights are copied unchanged. `src/vad.rs` compares each probability with the original.

The original runs each convolution on the 2 to 4 positions of one frame. ONNX Runtime computes
a convolution as a matrix product, which is several times faster over the positions of many
frames. The three large ones are therefore written as products. A product keeps the bits only
while it adds each sum in one pass, which its kernel does for up to 32 positions here. The two
small convolutions have one position, which takes another path, so they stay as they are.

Run: uv run scripts/split-silero.py
ONNX 1.19.1 has Windows wheels through Python 3.13.
"""

from pathlib import Path
from typing import Any

import numpy as np
import onnx
from onnx import TensorProto, helper, numpy_helper

ASSETS = Path(__file__).resolve().parent.parent / "assets"
PREFIX = "If_0_then_branch__Inline_0__"
HIDDEN = 128
GROUP = 8  # Frames in one product; `vad.rs` always sends a multiple of this.


def constants(graph: onnx.GraphProto) -> dict[str, np.ndarray]:
    found = {}
    for node in graph.node:
        for attribute in node.attribute:
            if node.op_type == "Constant" and attribute.name == "value":
                name = node.output[0].replace(PREFIX, "")
                found[name] = numpy_helper.to_array(attribute.t)
            if attribute.type == onnx.AttributeProto.GRAPH:
                found |= constants(attribute.g)
    return found


class Model:
    def __init__(self) -> None:
        self.nodes: list[onnx.NodeProto] = []
        self.weights: list[onnx.TensorProto] = []

    def weight(self, name: str, value: object, kind: type = np.int64) -> str:
        array = np.ascontiguousarray(np.asarray(value, kind))
        self.weights.append(numpy_helper.from_array(array, name))
        return name

    def add(
        self, op: str, inputs: list[str], outputs: list[str], **attributes: Any
    ) -> None:
        self.nodes.append(helper.make_node(op, inputs, outputs, **attributes))

    def save(
        self, name: str, inputs: dict[str, list], outputs: dict[str, list]
    ) -> None:
        def values(shapes: dict[str, list]) -> list[onnx.ValueInfoProto]:
            return [
                helper.make_tensor_value_info(key, TensorProto.FLOAT, shape)
                for key, shape in shapes.items()
            ]

        graph = helper.make_graph(
            self.nodes, name, values(inputs), values(outputs), self.weights
        )
        opset = [helper.make_opsetid("", 18)]
        model = helper.make_model(graph, opset_imports=opset, ir_version=8)
        onnx.checker.check_model(model)
        onnx.save(model, ASSETS / f"{name}.onnx")


def grouped(
    model: Model, index: int, weights: dict[str, np.ndarray], picks: list[list[int]]
) -> None:
    """Convolution `index` as a product. `picks` lists the three padded positions of each output."""
    source = f"encoder.{index}.reparam_conv"
    kernel = weights[f"{source}.weight"]
    outputs, inputs, width = kernel.shape
    positions = len(picks)
    name = f"layer{index}"
    model.add("Pad", [name, "around"], [f"{name}_padded"])
    picked = model.weight(f"picks{index}", picks)
    model.add("Gather", [f"{name}_padded", picked], [f"{name}_picked"], axis=1)
    model.add("Transpose", [f"{name}_picked"], [f"{name}_ordered"], perm=[0, 1, 3, 2])
    rows = model.weight(f"rows{index}", [-1, GROUP * positions, inputs * width])
    model.add("Reshape", [f"{name}_ordered", rows], [f"{name}_rows"])
    model.add("Transpose", [f"{name}_rows"], [f"{name}_columns"], perm=[0, 2, 1])
    matrix = model.weight(f"kernel{index}", kernel.reshape(outputs, -1), np.float32)
    model.add("MatMul", [matrix, f"{name}_columns"], [f"{name}_product"])
    bias = model.weight(
        f"bias{index}", weights[f"{source}.bias"].reshape(-1, 1), np.float32
    )
    model.add("Add", [f"{name}_product", bias], [f"{name}_biased"])
    model.add("Relu", [f"{name}_biased"], [f"{name}_active"])
    model.add("Transpose", [f"{name}_active"], [f"{name}_turned"], perm=[0, 2, 1])
    shape = model.weight(f"shape{index}", [-1, positions, outputs])
    model.add("Reshape", [f"{name}_turned", shape], [f"layer{index + 1}"])


def encoder(weights: dict[str, np.ndarray]) -> None:
    model = Model()
    basis = weights["stft.forward_basis_buffer"][:, 0, :]
    bins = basis.shape[0] // 2
    model.add(
        "MatMul", ["windows", model.weight("stft", basis.T, np.float32)], ["spectrum"]
    )
    halves = model.weight("halves", [bins, bins])
    model.add("Split", ["spectrum", halves], ["real", "imaginary"], axis=2)
    two = model.weight("two", 2.0, np.float32)
    model.add("Pow", ["real", two], ["real_power"])
    model.add("Pow", ["imaginary", two], ["imaginary_power"])
    model.add("Add", ["real_power", "imaginary_power"], ["power"])
    model.add("Sqrt", ["power"], ["layer0"])
    model.weight("around", [0, 1, 0, 0, 1, 0])
    grouped(model, 0, weights, [[0, 1, 2], [1, 2, 3], [2, 3, 4], [3, 4, 5]])
    grouped(model, 1, weights, [[0, 1, 2], [2, 3, 4]])
    model.add("Transpose", ["layer2"], ["channels2"], perm=[0, 2, 1])
    for index, stride in [(2, 2), (3, 1)]:
        source = f"encoder.{index}.reparam_conv"
        kernel = model.weight(f"kernel{index}", weights[f"{source}.weight"], np.float32)
        bias = model.weight(f"bias{index}", weights[f"{source}.bias"], np.float32)
        model.add(
            "Conv",
            [f"channels{index}", kernel, bias],
            [f"convolved{index}"],
            kernel_shape=[3],
            pads=[1, 1],
            strides=[stride],
        )
        model.add("Relu", [f"convolved{index}"], [f"channels{index + 1}"])
    model.add(
        "Reshape", ["channels4", model.weight("rows", [-1, 1, HIDDEN])], ["features"]
    )
    windows = [None, 4, basis.shape[1]]
    model.save("silero_encoder", {"windows": windows}, {"features": [None, 1, HIDDEN]})


def decoder(weights: dict[str, np.ndarray]) -> None:
    def gates(value: np.ndarray) -> np.ndarray:
        """PyTorch orders the gates input, forget, cell, output; ONNX input, output, forget, cell."""
        i, f, c, o = np.split(value, 4)
        return np.concatenate([i, o, f, c])

    def lstm(name: str) -> np.ndarray:
        return gates(weights[f"decoder.rnn.{name}"])

    model = Model()
    model.add("Split", ["state"], ["hidden", "cell"], axis=0, num_outputs=2)
    inputs = [
        "features",
        model.weight("input_weights", lstm("weight_ih")[None], np.float32),
        model.weight("hidden_weights", lstm("weight_hh")[None], np.float32),
        model.weight(
            "biases",
            np.concatenate([lstm("bias_ih"), lstm("bias_hh")])[None],
            np.float32,
        ),
        "",
        "hidden",
        "cell",
    ]
    model.add("LSTM", inputs, ["steps", "last_hidden", "last_cell"], hidden_size=HIDDEN)
    model.add("Concat", ["last_hidden", "last_cell"], ["stateN"], axis=0)
    model.add(
        "Reshape", ["steps", model.weight("columns", [-1, HIDDEN, 1])], ["columns_out"]
    )
    model.add("Relu", ["columns_out"], ["active"])
    kernel = model.weight("kernel", weights["decoder.decoder.2.weight"], np.float32)
    bias = model.weight(
        "bias", np.atleast_1d(weights["decoder.decoder.2.bias"]), np.float32
    )
    model.add("Conv", ["active", kernel, bias], ["logit"], kernel_shape=[1])
    model.add("Sigmoid", ["logit"], ["output"])
    state = [2, 1, HIDDEN]
    model.save(
        "silero_decoder",
        {"features": [None, 1, HIDDEN], "state": state},
        {"output": [None, 1, 1], "stateN": state},
    )


if __name__ == "__main__":
    original = onnx.load(ASSETS / "silero_vad.onnx")
    branch = next(node for node in original.graph.node if node.op_type == "If")
    sixteen = next(a.g for a in branch.attribute if a.name == "then_branch")
    weights = constants(sixteen)
    encoder(weights)
    decoder(weights)
