use iced::{
    Element, Event, Fill, Length, Point, Rectangle, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, renderer,
        widget::{Id, Operation, Tree, operation::Scrollable},
    },
};

use super::Message;

pub(super) const TARGETS: [&str; 7] = [
    "tour-timeline",
    "tour-import",
    "tour-speakers",
    "tour-analyze",
    "tour-listen",
    "tour-adjust",
    "tour-export",
];

pub(super) fn spotlight<'a>(
    workspace: Element<'a, Message>,
    coach: Element<'a, Message>,
    step: usize,
) -> Element<'a, Message> {
    Element::new(Spotlight {
        workspace,
        coach,
        target: Id::new(TARGETS[step]),
    })
}

struct Spotlight<'a> {
    workspace: Element<'a, Message>,
    coach: Element<'a, Message>,
    target: Id,
}

// Operations report unscrolled coordinates. Carry each scroll translation and
// viewport through its subtree so the opening follows the visible control.
struct FindTarget {
    id: Id,
    found: Option<Rectangle>,
    translation: Vector,
    clip: Rectangle,
    pending_scroll: Option<(Vector, Rectangle)>,
}

impl Operation for FindTarget {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
        let previous = (self.translation, self.clip);
        if let Some((translation, clip)) = self.pending_scroll.take() {
            self.translation = self.translation - translation;
            self.clip = clip;
        }
        visit(self);
        (self.translation, self.clip) = previous;
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.id) {
            self.found = (bounds + self.translation).intersection(&self.clip);
        }
    }

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        bounds: Rectangle,
        _content: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        self.pending_scroll = Some((
            translation,
            (bounds + self.translation)
                .intersection(&self.clip)
                .unwrap_or_default(),
        ));
    }
}

fn coach_position(size: Size, target: Rectangle, viewport: Rectangle) -> Point {
    let margin = 12.0;
    let gap = 16.0;
    let clamp = |x: f32, y: f32| {
        Point::new(
            x.clamp(
                viewport.x + margin,
                (viewport.x + viewport.width - size.width - margin).max(viewport.x + margin),
            ),
            y.clamp(
                viewport.y + margin,
                (viewport.y + viewport.height - size.height - margin).max(viewport.y + margin),
            ),
        )
    };
    [
        clamp(target.x - size.width - gap, target.y),
        clamp(target.x + target.width + gap, target.y),
        clamp(target.x, target.y + target.height + gap),
        clamp(target.x, target.y - size.height - gap),
    ]
    .into_iter()
    .find(|point| !Rectangle::new(*point, size).intersects(&target))
    .unwrap_or_else(|| clamp(viewport.x, viewport.y))
}

impl Widget<Message, Theme, iced::Renderer> for Spotlight<'_> {
    fn size(&self) -> Size<Length> {
        Size::new(Fill, Fill)
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.workspace), Tree::new(&self.coach)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.workspace, &self.coach]);
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let workspace =
            self.workspace
                .as_widget_mut()
                .layout(&mut tree.children[0], renderer, limits);
        let viewport = Rectangle::with_size(workspace.size());
        let mut finder = FindTarget {
            id: self.target.clone(),
            found: None,
            translation: Vector::ZERO,
            clip: viewport,
            pending_scroll: None,
        };
        self.workspace.as_widget_mut().operate(
            &mut tree.children[0],
            Layout::new(&workspace),
            renderer,
            &mut finder,
        );
        let target = finder.found.unwrap_or_default();
        let coach = self.coach.as_widget_mut().layout(
            &mut tree.children[1],
            renderer,
            &layout::Limits::new(
                Size::ZERO,
                Size::new(
                    (viewport.width - 24.0).max(1.0),
                    (viewport.height - 24.0).max(1.0),
                ),
            ),
        );
        let position = coach_position(coach.size(), target, viewport);
        // The third node stores the measured opening in this frame's layout.
        layout::Node::with_children(
            workspace.size(),
            vec![
                workspace,
                coach.move_to(position),
                layout::Node::new(target.size()).move_to(target.position()),
            ],
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        let children: Vec<_> = layout.children().collect();
        let target = children[2].bounds();
        self.workspace.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            children[0],
            if cursor.is_over(target) {
                cursor
            } else {
                mouse::Cursor::Unavailable
            },
            viewport,
        );
        let area = layout.bounds();
        let bottom = target.y + target.height;
        let right = target.x + target.width;
        for bounds in [
            Rectangle {
                height: (target.y - area.y).max(0.0),
                ..area
            },
            Rectangle {
                y: bottom,
                height: (area.y + area.height - bottom).max(0.0),
                ..area
            },
            Rectangle {
                x: area.x,
                y: target.y,
                width: (target.x - area.x).max(0.0),
                height: target.height,
            },
            Rectangle {
                x: right,
                y: target.y,
                width: (area.x + area.width - right).max(0.0),
                height: target.height,
            },
        ] {
            renderer.fill_quad(
                renderer::Quad {
                    bounds,
                    ..Default::default()
                },
                super::colors(theme).scrim,
            );
        }
        self.coach.as_widget().draw(
            &tree.children[1],
            renderer,
            theme,
            style,
            children[1],
            cursor,
            viewport,
        );
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let children: Vec<_> = layout.children().collect();
        self.coach.as_widget_mut().update(
            &mut tree.children[1],
            event,
            children[1],
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        let pointer = matches!(event, Event::Mouse(_) | Event::Touch(_));
        let in_target = match event {
            Event::Touch(
                iced::touch::Event::FingerPressed { position, .. }
                | iced::touch::Event::FingerMoved { position, .. }
                | iced::touch::Event::FingerLifted { position, .. },
            ) => children[2].bounds().contains(*position),
            _ => cursor.is_over(children[2].bounds()),
        };
        if !shell.is_event_captured() && (!pointer || in_target) {
            self.workspace.as_widget_mut().update(
                &mut tree.children[0],
                event,
                children[0],
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
            if pointer {
                shell.invalidate_layout();
            }
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        for ((widget, state), child) in [&mut self.workspace, &mut self.coach]
            .into_iter()
            .zip(&mut tree.children)
            .zip(layout.children())
        {
            widget
                .as_widget_mut()
                .operate(state, child, renderer, operation);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        let children: Vec<_> = layout.children().collect();
        if cursor.is_over(children[1].bounds()) {
            self.coach.as_widget().mouse_interaction(
                &tree.children[1],
                children[1],
                cursor,
                viewport,
                renderer,
            )
        } else if cursor.is_over(children[2].bounds()) {
            self.workspace.as_widget().mouse_interaction(
                &tree.children[0],
                children[0],
                cursor,
                viewport,
                renderer,
            )
        } else {
            mouse::Interaction::None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coach_stays_on_screen_and_clear_of_each_target() {
        for viewport in [Size::new(1000.0, 700.0), Size::new(2560.0, 1360.0)] {
            let area = Rectangle::with_size(viewport);
            for target in [
                Rectangle::new(Point::new(650.0, 12.0), Size::new(120.0, 40.0)),
                Rectangle::new(
                    Point::new(viewport.width - 330.0, 350.0),
                    Size::new(308.0, 118.0),
                ),
                Rectangle::new(
                    Point::new(12.0, 70.0),
                    Size::new(viewport.width - 380.0, viewport.height - 150.0),
                ),
            ] {
                let coach = Rectangle::new(
                    coach_position(Size::new(320.0, 180.0), target, area),
                    Size::new(320.0, 180.0),
                );
                assert!(!coach.intersects(&target), "{coach:?} overlaps {target:?}");
                assert_eq!(coach.intersection(&area), Some(coach));
            }
        }
    }

    #[test]
    fn target_uses_scroll_translation_and_visible_clip() {
        let id = Id::new("target");
        let mut finder = FindTarget {
            id: id.clone(),
            found: None,
            translation: Vector::ZERO,
            clip: Rectangle::with_size(Size::new(1000.0, 700.0)),
            pending_scroll: None,
        };
        finder.pending_scroll = Some((
            Vector::new(0.0, 200.0),
            Rectangle::new(Point::new(600.0, 100.0), Size::new(300.0, 400.0)),
        ));
        finder.traverse(&mut |operation| {
            operation.container(
                Some(&id),
                Rectangle::new(Point::new(610.0, 280.0), Size::new(120.0, 60.0)),
            )
        });
        assert_eq!(
            finder.found,
            Some(Rectangle::new(
                Point::new(610.0, 100.0),
                Size::new(120.0, 40.0)
            ))
        );
        assert_eq!(finder.translation, Vector::ZERO);
    }
}
