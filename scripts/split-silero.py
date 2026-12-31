# /// script
# requires-python = ">=3.11"
# dependencies = ["numpy>=2", "onnx==1.19.1"]
# ///
"""Split the 16 kHz branch of assets/silero_vad.onnx into two models.

The encoder looks at one frame at a time, so frames can run in batches on every core. The
decoder holds the LSTM that carries state from frame to frame, so it runs each track in order.
The weights are copied unchanged; `src/vad.rs` tests that the pair returns the same bits.

Run: uv run scripts/split-silero.py
"""

from pathlib import Path

import numpy as np
import onnx
from onnx import TensorProto, helper, numpy_helper

ASSETS = Path(__file__).resolve().parent.parent / "assets"
PREFIX = "If_0_then_branch__Inline_0__"
FRAME = 576  # 64 samples of the previous frame, then 512 new ones
HIDDEN = 128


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

    def add(self, op: str, inputs: list[str], outputs: list[str], **attributes: object) -> None:
        self.nodes.append(helper.make_node(op, inputs, outputs, **attributes))

    def save(self, name: str, inputs: dict[str, list], outputs: dict[str, list]) -> None:
        def values(shapes: dict[str, list]) -> list[onnx.ValueInfoProto]:
            return [
                helper.make_tensor_value_info(key, TensorProto.FLOAT, shape)
                for key, shape in shapes.items()
            ]

        graph = helper.make_graph(self.nodes, name, values(inputs), values(outputs), self.weights)
        opset = [helper.make_opsetid("", 18)]
        model = helper.make_model(graph, opset_imports=opset, ir_version=8)
        onnx.checker.check_model(model)
        onnx.save(model, ASSETS / f"{name}.onnx")


def encoder(weights: dict[str, np.ndarray]) -> None:
    model = Model()
    one = model.weight("one", [1])
    model.add("Pad", ["input", model.weight("pads", [0, 0, 0, 64])], ["padded"], mode="reflect")
    model.add("Unsqueeze", ["padded", one], ["wave"])
    basis = model.weight("stft", weights["stft.forward_basis_buffer"], np.float32)
    model.add("Conv", ["wave", basis], ["spectrum"], kernel_shape=[256], strides=[128])
    middle = model.weight("middle", [129])
    end = model.weight("end", [2**63 - 1])
    model.add("Slice", ["spectrum", model.weight("start", [0]), middle, one], ["real"])
    model.add("Slice", ["spectrum", middle, end, one], ["imaginary"])
    two = model.weight("two", 2.0, np.float32)
    model.add("Pow", ["real", two], ["real_power"])
    model.add("Pow", ["imaginary", two], ["imaginary_power"])
    model.add("Add", ["real_power", "imaginary_power"], ["power"])
    model.add("Sqrt", ["power"], ["layer0"])
    for index, stride in enumerate([1, 2, 2, 1]):
        source = f"encoder.{index}.reparam_conv"
        kernel = model.weight(f"kernel{index}", weights[f"{source}.weight"], np.float32)
        bias = model.weight(f"bias{index}", weights[f"{source}.bias"], np.float32)
        model.add(
            "Conv",
            [f"layer{index}", kernel, bias],
            [f"convolved{index}"],
            kernel_shape=[3],
            pads=[1, 1],
            strides=[stride],
        )
        model.add("Relu", [f"convolved{index}"], [f"layer{index + 1}"])
    model.add("Reshape", ["layer4", model.weight("rows", [-1, 1, HIDDEN])], ["features"])
    model.save("silero_encoder", {"input": ["n", FRAME]}, {"features": ["n", 1, HIDDEN]})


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
            "biases", np.concatenate([lstm("bias_ih"), lstm("bias_hh")])[None], np.float32
        ),
        "",
        "hidden",
        "cell",
    ]
    model.add("LSTM", inputs, ["steps", "last_hidden", "last_cell"], hidden_size=HIDDEN)
    model.add("Concat", ["last_hidden", "last_cell"], ["stateN"], axis=0)
    model.add("Reshape", ["steps", model.weight("columns", [-1, HIDDEN, 1])], ["columns_out"])
    model.add("Relu", ["columns_out"], ["active"])
    kernel = model.weight("kernel", weights["decoder.decoder.2.weight"], np.float32)
    bias = model.weight("bias", np.atleast_1d(weights["decoder.decoder.2.bias"]), np.float32)
    model.add("Conv", ["active", kernel, bias], ["logit"], kernel_shape=[1])
    model.add("Sigmoid", ["logit"], ["output"])
    state = [2, 1, HIDDEN]
    model.save(
        "silero_decoder",
        {"features": ["n", 1, HIDDEN], "state": state},
        {"output": ["n", 1, 1], "stateN": state},
    )


if __name__ == "__main__":
    original = onnx.load(ASSETS / "silero_vad.onnx")
    branch = next(node for node in original.graph.node if node.op_type == "If")
    sixteen = next(a.g for a in branch.attribute if a.name == "then_branch")
    weights = constants(sixteen)
    encoder(weights)
    decoder(weights)
