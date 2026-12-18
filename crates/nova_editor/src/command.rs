use std::collections::VecDeque;

pub trait Command<T>: Send + Sync {
    fn execute(&mut self, target: &mut T);
    fn undo(&mut self, target: &mut T);
}

pub struct CommandStack<T> {
    limit: usize,
    undo: VecDeque<Box<dyn Command<T>>>,
    redo: Vec<Box<dyn Command<T>>>,
}

impl<T> CommandStack<T> {
    pub fn new(limit: usize) -> Self {
        Self {
            limit,
            undo: VecDeque::new(),
            redo: Vec::new(),
        }
    }

    pub fn execute(&mut self, mut command: impl Command<T> + 'static, target: &mut T) {
        command.execute(target);
        self.redo.clear();
        if self.limit > 0 {
            if self.undo.len() == self.limit {
                self.undo.pop_front();
            }
            self.undo.push_back(Box::new(command));
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self, target: &mut T) -> bool {
        let Some(mut command) = self.undo.pop_back() else {
            return false;
        };
        command.undo(target);
        self.redo.push(command);
        true
    }

    pub fn redo(&mut self, target: &mut T) -> bool {
        let Some(mut command) = self.redo.pop() else {
            return false;
        };
        command.execute(target);
        self.undo.push_back(command);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Append(char);

    impl Command<String> for Append {
        fn execute(&mut self, target: &mut String) {
            target.push(self.0);
        }

        fn undo(&mut self, target: &mut String) {
            assert_eq!(target.pop(), Some(self.0));
        }
    }

    #[test]
    fn empty_history_does_nothing() {
        let mut stack = CommandStack::new(3);
        let mut target = String::from("unchanged");
        assert!(!stack.can_undo());
        assert!(!stack.can_redo());
        assert!(!stack.undo(&mut target));
        assert!(!stack.redo(&mut target));
        assert_eq!(target, "unchanged");
    }

    #[test]
    fn undo_and_redo_restore_commands_in_order() {
        let mut stack = CommandStack::new(3);
        let mut target = String::new();
        stack.execute(Append('a'), &mut target);
        stack.execute(Append('b'), &mut target);
        assert_eq!(target, "ab");
        assert!(stack.can_undo());
        assert!(!stack.can_redo());
        assert!(stack.undo(&mut target));
        assert_eq!(target, "a");
        assert!(stack.undo(&mut target));
        assert_eq!(target, "");
        assert!(!stack.can_undo());
        assert!(stack.can_redo());
        assert!(stack.redo(&mut target));
        assert_eq!(target, "a");
        assert!(stack.redo(&mut target));
        assert_eq!(target, "ab");
        assert!(!stack.can_redo());
        assert!(stack.undo(&mut target));
        assert_eq!(target, "a");
    }

    #[test]
    fn executing_after_undo_discards_the_redo_branch() {
        let mut stack = CommandStack::new(3);
        let mut target = String::new();
        for ch in ['a', 'b', 'c'] {
            stack.execute(Append(ch), &mut target);
        }
        assert!(stack.undo(&mut target));
        assert!(stack.undo(&mut target));
        stack.execute(Append('d'), &mut target);
        assert!(!stack.can_redo());
        assert!(!stack.redo(&mut target));
        assert_eq!(target, "ad");
        assert!(stack.undo(&mut target));
        assert_eq!(target, "a");
        assert!(stack.redo(&mut target));
        assert_eq!(target, "ad");
    }

    #[test]
    fn history_limit_evicts_oldest_commands_without_reverting_them() {
        let mut stack = CommandStack::new(2);
        let mut target = String::new();
        for ch in ['a', 'b', 'c'] {
            stack.execute(Append(ch), &mut target);
        }
        assert_eq!(target, "abc");
        assert!(stack.undo(&mut target));
        assert!(stack.undo(&mut target));
        assert!(!stack.undo(&mut target));
        assert_eq!(target, "a");
        assert!(stack.redo(&mut target));
        assert!(stack.redo(&mut target));
        assert!(!stack.redo(&mut target));
        assert_eq!(target, "abc");
    }

    #[test]
    fn zero_limit_executes_without_recording() {
        let mut stack = CommandStack::new(0);
        let mut target = String::new();
        stack.execute(Append('a'), &mut target);
        assert!(!stack.undo(&mut target));
        assert!(!stack.redo(&mut target));
        assert_eq!(target, "a");
    }
}
