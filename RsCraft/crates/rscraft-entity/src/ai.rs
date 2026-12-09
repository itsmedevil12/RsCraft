//! 1.8.9 `EntityAITasks`.
//!
//! Vanilla runs a list of `(priority, mutexBits, task)` entries in insertion
//! order. Every tick it stops entries whose `continueExecuting` went false,
//! starts newly eligible ones whose mutex bits do not collide with the running
//! set, then calls `updateTask` on every running entry. There is no cadence
//! beyond that: tasks that want to run slowly keep their own counters.

use crate::mob::{EntityWorld, Mob};
use rscraft_worldgen::random::JavaRandom;

/// What a task may read and change during one tick.
pub struct AiContext<'a> {
    pub mob: &'a mut Mob,
    pub world: &'a dyn EntityWorld,
    pub rng: &'a mut JavaRandom,
}

/// One 1.8 AI task.
pub trait AiTask: std::fmt::Debug {
    fn mutex_bits(&self) -> i32;
    fn should_execute(&mut self, cx: &mut AiContext) -> bool;
    fn continue_executing(&mut self, cx: &mut AiContext) -> bool {
        self.should_execute(cx)
    }
    fn start(&mut self, _cx: &mut AiContext) {}
    fn reset(&mut self, _cx: &mut AiContext) {}
    fn update(&mut self, _cx: &mut AiContext) {}
}

struct Entry {
    priority: i32,
    task: Box<dyn AiTask>,
    running: bool,
}

/// The task list for one mob (1.8's `tasks` or `targetTasks`).
#[derive(Default)]
pub struct AiTasks {
    entries: Vec<Entry>,
    tick_count: i32,
}

impl AiTasks {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a task. Equal priorities keep insertion order, as vanilla does.
    pub fn add(&mut self, priority: i32, task: impl AiTask + 'static) {
        self.entries.push(Entry {
            priority,
            task: Box::new(task),
            running: false,
        });
        self.entries.sort_by_key(|entry| entry.priority);
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn running(&self) -> usize {
        self.entries.iter().filter(|entry| entry.running).count()
    }

    pub fn tick(&mut self, cx: &mut AiContext) {
        self.tick_count = self.tick_count.wrapping_add(1);
        for index in 0..self.entries.len() {
            if self.entries[index].running && !self.entries[index].task.continue_executing(cx) {
                self.entries[index].task.reset(cx);
                self.entries[index].running = false;
            }
            if !self.entries[index].running {
                let bits = self.entries[index].task.mutex_bits();
                let used = self
                    .entries
                    .iter()
                    .filter(|entry| entry.running)
                    .fold(0, |acc, entry| acc | entry.task.mutex_bits());
                if bits & used == 0 && self.entries[index].task.should_execute(cx) {
                    self.entries[index].task.start(cx);
                    self.entries[index].running = true;
                }
            }
        }
        for entry in &mut self.entries {
            if entry.running {
                entry.task.update(cx);
            }
        }
    }

    /// Stops every running task (1.8 `onTaskStopped`).
    pub fn stop_all(&mut self, cx: &mut AiContext) {
        for entry in &mut self.entries {
            if entry.running {
                entry.task.reset(cx);
                entry.running = false;
            }
        }
    }

    pub fn tick_count(&self) -> i32 {
        self.tick_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mob::tests::{TestWorld, test_mob};

    #[derive(Debug)]
    struct Probe {
        bits: i32,
        should: bool,
        keep: bool,
        starts: usize,
        resets: usize,
        updates: usize,
    }
    impl AiTask for Probe {
        fn mutex_bits(&self) -> i32 {
            self.bits
        }
        fn should_execute(&mut self, _cx: &mut AiContext) -> bool {
            self.should
        }
        fn continue_executing(&mut self, _cx: &mut AiContext) -> bool {
            self.keep
        }
        fn start(&mut self, _cx: &mut AiContext) {
            self.starts += 1;
        }
        fn reset(&mut self, _cx: &mut AiContext) {
            self.resets += 1;
        }
        fn update(&mut self, _cx: &mut AiContext) {
            self.updates += 1;
        }
    }

    fn tick(tasks: &mut AiTasks, mob: &mut Mob, world: &TestWorld, rng: &mut JavaRandom) {
        let mut cx = AiContext { mob, world, rng };
        tasks.tick(&mut cx);
    }

    #[test]
    fn tasks_start_in_priority_order_and_respect_mutex_bits() {
        let mut tasks = AiTasks::new();
        tasks.add(
            2,
            Probe {
                bits: 1,
                should: true,
                keep: true,
                starts: 0,
                resets: 0,
                updates: 0,
            },
        );
        tasks.add(
            1,
            Probe {
                bits: 1,
                should: true,
                keep: true,
                starts: 0,
                resets: 0,
                updates: 0,
            },
        );
        tasks.add(
            0,
            Probe {
                bits: 2,
                should: true,
                keep: true,
                starts: 0,
                resets: 0,
                updates: 0,
            },
        );
        let mut mob = test_mob();
        let world = TestWorld::flat(64);
        let mut rng = JavaRandom::new(1);
        tick(&mut tasks, &mut mob, &world, &mut rng);
        // Priority 0 (bits 2) and priority 1 (bits 1) run; priority 2 collides.
        assert_eq!(tasks.running(), 2);
    }

    #[test]
    fn stopping_and_restarting_matches_should_and_continue() {
        let mut tasks = AiTasks::new();
        tasks.add(
            0,
            Probe {
                bits: 1,
                should: true,
                keep: false,
                starts: 0,
                resets: 0,
                updates: 0,
            },
        );
        let mut mob = test_mob();
        let world = TestWorld::flat(64);
        let mut rng = JavaRandom::new(1);
        tick(&mut tasks, &mut mob, &world, &mut rng);
        assert_eq!(tasks.running(), 1, "starts on the first tick");
        tick(&mut tasks, &mut mob, &world, &mut rng);
        // 1.8 restarts in the same tick when `shouldExecute` is still true.
        assert_eq!(tasks.running(), 1, "keep=false restarts");
        tick(&mut tasks, &mut mob, &world, &mut rng);
        assert_eq!(tasks.tick_count(), 3);
    }
}
