use bevy::prelude::{Message, Resource};
use std::collections::VecDeque;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DialogueMessage {
    pub speaker: String,
    pub text: String,
    pub choices: Vec<DialogueChoice>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DialogueChoice {
    pub id: String,
    pub label: String,
    pub branch: Vec<DialogueMessage>,
}

#[derive(Clone, Debug, Eq, Message, PartialEq)]
pub enum DialogueEvent {
    Advanced,
    Chosen(String),
}

#[derive(Debug, Default, Resource)]
pub struct Dialogue {
    messages: VecDeque<DialogueMessage>,
    selection: usize,
}

impl Dialogue {
    pub fn enqueue(&mut self, messages: impl IntoIterator<Item = DialogueMessage>) {
        self.messages.extend(messages);
    }

    pub fn current(&self) -> Option<&DialogueMessage> {
        self.messages.front()
    }

    pub fn selected_choice(&self) -> Option<usize> {
        self.current()?.choices.get(self.selection)?;
        Some(self.selection)
    }

    pub fn select(&mut self, choice: usize) -> bool {
        if self
            .current()
            .is_some_and(|line| choice < line.choices.len())
        {
            self.selection = choice;
            true
        } else {
            false
        }
    }

    /// Applies edge-triggered input. Movement wraps; confirm advances only one message.
    pub fn input(&mut self, previous: bool, next: bool, confirm: bool) -> Option<DialogueEvent> {
        let count = self.current()?.choices.len();
        if count != 0 && previous != next {
            self.selection = if next {
                (self.selection + 1) % count
            } else if self.selection == 0 {
                count - 1
            } else {
                self.selection - 1
            };
        }
        if !confirm {
            return None;
        }
        let message = self.messages.pop_front()?;
        let selected = std::mem::take(&mut self.selection);
        match message.choices.into_iter().nth(selected) {
            None => Some(DialogueEvent::Advanced),
            Some(choice) => {
                for line in choice.branch.into_iter().rev() {
                    self.messages.push_front(line);
                }
                Some(DialogueEvent::Chosen(choice.id))
            }
        }
    }
}
