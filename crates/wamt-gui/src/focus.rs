//! Tab / Shift+Tab between the text inputs of the widget tree.
use iced::Rectangle;
use iced::advanced::subscription::{EventStream, Hasher, Recipe};
use iced::advanced::widget::Id;
use iced::advanced::widget::operation;
use iced::advanced::widget::operation::Focusable;
use iced::advanced::widget::operation::Operation;
use iced::advanced::widget::operation::focusable::Count;
use iced::event::Status;
use iced::futures::stream::BoxStream;
use iced::futures::{StreamExt, future};
use iced::keyboard::Key;
use iced::keyboard::Modifiers;
use iced::keyboard::key::Named;
use std::any::TypeId;
use std::hash::Hash;

/// Where the focus should move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Next,
    Previous,
}

/// Tab / Shift+Tab pulled out of the keyboard stream.
pub fn subscription<M: Clone + Send + 'static>(on_focus: fn(Focus) -> M) -> iced::Subscription<M> {
    iced::advanced::subscription::from_recipe(Tab(on_focus))
}

/// `Subscription::filter_map` refuses closures that capture, so the message
/// constructor is carried by a [`Recipe`] instead.
struct Tab<M>(fn(Focus) -> M);

impl<M: Clone + Send + 'static> Recipe for Tab<M> {
    type Output = M;

    fn hash(&self, state: &mut Hasher) {
        TypeId::of::<Tab<M>>().hash(state);
        self.0.hash(state);
    }

    fn stream(self: Box<Self>, input: EventStream) -> BoxStream<'static, M> {
        let on_focus = self.0;

        input
            .filter_map(move |event| future::ready(tab(event).map(on_focus)))
            .boxed()
    }
}

fn tab(event: iced::advanced::subscription::Event) -> Option<Focus> {
    match event {
        iced::advanced::subscription::Event::Interaction {
            event:
                iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key: Key::Named(Named::Tab),
                    modifiers,
                    ..
                }),
            status: Status::Ignored,
            ..
        } => {
            // Only the two plain combinations: Ctrl+Tab or Alt+Tab should not
            // move the focus out from under the user.
            if modifiers == Modifiers::SHIFT {
                Some(Focus::Previous)
            } else if modifiers == Modifiers::NONE {
                Some(Focus::Next)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// The command that moves the focus, wrapping at both ends.
pub fn task<M: Send + 'static>(focus: Focus) -> iced::Task<M> {
    let operation: Box<dyn Operation<M>> = match focus {
        Focus::Next => Box::new(operation::then(operation::focusable::count(), |count| {
            Wrap {
                count,
                current: 0,
                forward: true,
            }
        })),
        Focus::Previous => Box::new(operation::then(operation::focusable::count(), |count| {
            Wrap {
                count,
                current: 0,
                forward: false,
            }
        })),
    };

    iced::advanced::widget::operate(operation)
}

/// Focuses one named input, wherever it sits in the tree.
pub fn to_field<M: Send + 'static>(name: &'static str) -> iced::Task<M> {
    iced::advanced::widget::operate(operation::focusable::focus(Id::new(name)))
}

/// Focuses the focusable widget at `target` and unfocuses every other one.
/// iced's own `focus_next` / `focus_previous` let the focus fall off the end of
/// the tree; the modulo here is what keeps it on.
struct Wrap {
    count: Count,
    current: usize,
    forward: bool,
}

impl<M> Operation<M> for Wrap {
    fn focusable(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        let total = self.count.total;

        if total == 0 {
            return;
        }

        let target = match self.count.focused {
            None if self.forward => 0,
            None => total - 1,
            Some(focused) if self.forward => (focused + 1) % total,
            Some(focused) => (focused + total - 1) % total,
        };

        if self.current == target {
            state.focus();
        } else {
            state.unfocus();
        }

        self.current += 1;
    }

    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<M>)) {
        operate(self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::futures::executor::block_on;
    use iced::keyboard::key::{Code, Physical};
    use iced::window;

    fn press(key: Key, modifiers: Modifiers) -> iced::advanced::subscription::Event {
        iced::advanced::subscription::Event::Interaction {
            window: window::Id::unique(),
            event: iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                modified_key: key.clone(),
                key: key.clone(),
                physical_key: Physical::Code(Code::Tab),
                location: iced::keyboard::Location::Standard,
                modifiers,
                text: Some("\t".into()),
                repeat: false,
            }),
            status: Status::Ignored,
        }
    }

    #[test]
    fn tab_and_shift_tab_decode() {
        let recipe = Box::new(Tab(|f| f));
        let input = iced::futures::stream::iter(vec![
            press(Key::Named(Named::Tab), Modifiers::empty()),
            press(Key::Named(Named::Tab), Modifiers::SHIFT),
            press(Key::Named(Named::Tab), Modifiers::CTRL),
            press(Key::Named(Named::Enter), Modifiers::empty()),
        ])
        .boxed();

        let mut stream = recipe.stream(input);

        assert_eq!(block_on(stream.next()), Some(Focus::Next));
        assert_eq!(block_on(stream.next()), Some(Focus::Previous));
        assert_eq!(block_on(stream.next()), None);
        assert_eq!(block_on(stream.next()), None);
    }
}
