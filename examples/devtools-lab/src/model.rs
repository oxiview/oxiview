//! Reactive task-board model with labeled signals and memos for Inspector introspection.

use oxiview::{Memo, ReactiveError, Signal, memo, signal, style::AppearanceMode};

/// Single task item rendered in the keyed `For` list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TaskItem {
    /// Stable key identifying this task across list edits and hot patches.
    pub(crate) id: u64,
    /// Task title shown in the board row.
    pub(crate) title: String,
    /// Whether the task is completed.
    pub(crate) done: bool,
    /// Category tag shown as a compact pill.
    pub(crate) tag: &'static str,
}

/// Visibility filter applied to the task list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TaskFilter {
    /// Show every task.
    All,
    /// Show only incomplete tasks.
    Active,
    /// Show only completed tasks.
    Done,
}

impl TaskFilter {
    /// Maps a segmented control index (`0..=2`) to a filter variant.
    pub(crate) const fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Active,
            2 => Self::Done,
            _ => Self::All,
        }
    }
}

/// Root-scoped reactive state for the DevTools Lab task board.
///
/// All signals and memos carry explicit labels via `set_label` so they appear
/// cleanly in the Inspector's Signals dependency DAG and trigger trace.
#[derive(Clone, Copy)]
pub(crate) struct BoardState {
    /// Ordered list of all tasks.
    pub(crate) tasks: Signal<Vec<TaskItem>>,
    /// Active visibility filter (`0 = All`, `1 = Active`, `2 = Done`).
    pub(crate) filter_index: Signal<usize>,
    /// Draft title bound to the composer `TextField`.
    pub(crate) draft_title: Signal<String>,
    /// Appearance index (`0 = Light`, `1 = Dark`).
    pub(crate) appearance_index: Signal<usize>,
    /// Monotonically increasing task identifier counter.
    pub(crate) next_id: Signal<u64>,
    /// Total interactive pointer/button activations.
    pub(crate) interaction_count: Signal<u64>,
    /// Derived count of completed tasks.
    pub(crate) completed_count: Memo<usize>,
    /// Derived completion fraction in `[0.0, 1.0]`.
    pub(crate) progress_ratio: Memo<f64>,
    /// Signal mirroring `progress_ratio` for `Progress::determinate`.
    pub(crate) progress_signal: Signal<f64>,
    /// Filtered task list fed into `keyed_for`.
    pub(crate) filtered_tasks: Signal<Vec<TaskItem>>,
}

impl BoardState {
    /// Creates the labeled reactive task-board state inside the current owner scope.
    pub(crate) fn new() -> Result<Self, ReactiveError> {
        let initial = default_tasks();
        let initial_done = initial.iter().filter(|t| t.done).count();
        let initial_ratio = ratio(initial_done, initial.len());

        let tasks = signal(initial.clone())?;
        tasks.set_label("tasks")?;

        let filter_index = signal(0_usize)?;
        filter_index.set_label("filter_index")?;

        let draft_title = signal(String::new())?;
        draft_title.set_label("draft_title")?;

        let appearance_index = signal(0_usize)?;
        appearance_index.set_label("appearance_index")?;

        let next_id = signal(5_u64)?;
        next_id.set_label("next_id")?;

        let interaction_count = signal(0_u64)?;
        interaction_count.set_label("interaction_count")?;

        let completed_count = memo(move || {
            let list = tasks.get()?;
            Ok(list.iter().filter(|task| task.done).count())
        })?;
        completed_count.set_label("completed_count")?;

        let progress_ratio = memo(move || {
            let total = tasks.get()?.len();
            let done = completed_count.get()?;
            Ok(ratio(done, total))
        })?;
        progress_ratio.set_label("progress_ratio")?;

        let progress_signal = signal(initial_ratio)?;
        progress_signal.set_label("progress_signal")?;

        let filtered_tasks = signal(initial)?;
        filtered_tasks.set_label("filtered_tasks")?;

        Ok(Self {
            tasks,
            filter_index,
            draft_title,
            appearance_index,
            next_id,
            interaction_count,
            completed_count,
            progress_ratio,
            progress_signal,
            filtered_tasks,
        })
    }

    /// Toggles the completion state of the task with the given `id`.
    pub(crate) fn toggle_task(&self, id: u64) -> Result<(), ReactiveError> {
        self.interaction_count.update(|count| *count += 1)?;
        self.tasks.update(|list| {
            if let Some(item) = list.iter_mut().find(|task| task.id == id) {
                item.done = !item.done;
            }
        })
    }

    /// Appends a new task from `draft_title` (or a fallback title if empty).
    pub(crate) fn add_draft_task(&self) -> Result<(), ReactiveError> {
        self.interaction_count.update(|count| *count += 1)?;
        let raw = self.draft_title.get()?;
        let trimmed = raw.trim();
        let id = self.next_id.get()?;
        self.next_id.set(id + 1)?;
        let title = if trimmed.is_empty() {
            format!("Follow-up item #{id}")
        } else {
            trimmed.to_owned()
        };
        self.tasks.update(|list| {
            list.push(TaskItem {
                id,
                title,
                done: false,
                tag: "Board",
            });
        })?;
        self.draft_title.set(String::new())
    }

    /// Returns the currently selected appearance mode.
    pub(crate) fn appearance_mode(&self) -> AppearanceMode {
        if self.appearance_index.get().unwrap_or(0) == 1 {
            AppearanceMode::Dark
        } else {
            AppearanceMode::Light
        }
    }
}

/// Computes the filtered task vector for a given filter index.
pub(crate) fn filter_tasks(tasks: &[TaskItem], filter_index: usize) -> Vec<TaskItem> {
    let filter = TaskFilter::from_index(filter_index);
    tasks
        .iter()
        .filter(|task| match filter {
            TaskFilter::All => true,
            TaskFilter::Active => !task.done,
            TaskFilter::Done => task.done,
        })
        .cloned()
        .collect()
}

fn ratio(done: usize, total: usize) -> f64 {
    if total == 0 {
        0.0
    } else {
        done as f64 / total as f64
    }
}

fn default_tasks() -> Vec<TaskItem> {
    vec![
        TaskItem {
            id: 1,
            title: "Inspect retained node box model in Elements".into(),
            done: true,
            tag: "Inspector",
        },
        TaskItem {
            id: 2,
            title: "Trace signal-to-effect edges in Signals tab".into(),
            done: false,
            tag: "Reactive",
        },
        TaskItem {
            id: 3,
            title: "Export Chrome trace from Performance profiler".into(),
            done: false,
            tag: "Profile",
        },
        TaskItem {
            id: 4,
            title: "Verify deterministic replay digest parity".into(),
            done: false,
            tag: "Replay",
        },
    ]
}
