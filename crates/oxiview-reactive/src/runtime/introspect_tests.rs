use super::*;
use crate::{ReactiveError, Scope, batch, effect, memo, signal};
use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    rc::Rc,
};

fn require_send_sync<T: Send + Sync + 'static>() {}

#[test]
fn snapshot_and_trace_types_are_send_sync() {
    require_send_sync::<ReactiveNodeId>();
    require_send_sync::<GraphSnapshot>();
    require_send_sync::<ScopeSnapshot>();
    require_send_sync::<SignalSnapshot>();
    require_send_sync::<ComputationKind>();
    require_send_sync::<ComputationSnapshot>();
    require_send_sync::<TriggerKind>();
    require_send_sync::<TriggerEvent>();
}

fn find_scope(snapshot: &GraphSnapshot, id: ReactiveNodeId) -> Result<&ScopeSnapshot> {
    snapshot
        .scopes
        .iter()
        .find(|scope| scope.id == id)
        .ok_or(ReactiveError::Disposed)
}

fn find_signal(snapshot: &GraphSnapshot, id: ReactiveNodeId) -> Result<&SignalSnapshot> {
    snapshot
        .signals
        .iter()
        .find(|entry| entry.id == id)
        .ok_or(ReactiveError::Disposed)
}

fn find_computation(snapshot: &GraphSnapshot, id: ReactiveNodeId) -> Result<&ComputationSnapshot> {
    snapshot
        .computations
        .iter()
        .find(|entry| entry.id == id)
        .ok_or(ReactiveError::Disposed)
}

struct ExpectedComputation<'a> {
    owner: ReactiveNodeId,
    kind: ComputationKind,
    label: &'a str,
    line: u32,
    dependencies: &'a [ReactiveNodeId],
    runs: u64,
}

fn assert_computation_snapshot(comp: &ComputationSnapshot, expected: ExpectedComputation<'_>) {
    assert_eq!(comp.owner, expected.owner);
    assert_eq!(comp.kind, expected.kind);
    assert_eq!(comp.label.as_deref(), Some(expected.label));
    assert_eq!(comp.location.file(), file!());
    assert_eq!(comp.location.line(), expected.line);
    assert_eq!(comp.dependencies, expected.dependencies);
    assert_eq!(comp.runs, expected.runs);
    assert!(!comp.failed);
}

#[test]
fn graph_snapshot_captures_signal_memo_effect_shape_labels_locations_and_counters() -> Result<()> {
    let parent = Scope::new()?;
    let child = parent.run(Scope::new)?;
    let observed = Rc::new(Cell::new(0));
    let sink = Rc::clone(&observed);

    let (source, doubled, watcher, sig_line, memo_line, eff_line) = child.run(|| {
        let sig_line = line!() + 1;
        let source = signal(2_i32)?;
        source.set_label("count")?;

        let memo_line = line!() + 1;
        let doubled = memo(move || Ok(source.get()? * 2))?;
        doubled.set_label(Cow::Owned(String::from("doubled")))?;

        let eff_line = line!() + 1;
        let watcher = effect(move || {
            sink.set(doubled.get()?);
            Ok(())
        })?;
        watcher.set_label("watcher")?;

        Ok((source, doubled, watcher, sig_line, memo_line, eff_line))
    })?;

    source.set(3)?;
    assert!(!source.set_if_changed(3)?);
    source.update(|value| *value += 1)?;
    assert_eq!(observed.get(), 8);

    let snapshot = graph_snapshot()?;

    assert!(find_scope(&snapshot, parent.id())?.parent.is_some());
    assert_eq!(find_scope(&snapshot, child.id())?.parent, Some(parent.id()));

    let sig_snap = find_signal(&snapshot, source.id())?;
    assert_eq!(sig_snap.owner, child.id());
    assert_eq!(sig_snap.label.as_deref(), Some("count"));
    assert_eq!(sig_snap.location.file(), file!());
    assert_eq!(sig_snap.location.line(), sig_line);
    assert_eq!(sig_snap.subscribers, vec![doubled.id()]);
    assert_eq!(sig_snap.writes, 2);

    // Memo backing signals are collapsed into the memo node, not exposed as user signals.
    let child_signals = snapshot
        .signals
        .iter()
        .filter(|entry| entry.owner == child.id())
        .count();
    assert_eq!(child_signals, 1);

    assert_computation_snapshot(
        find_computation(&snapshot, doubled.id())?,
        ExpectedComputation {
            owner: child.id(),
            kind: ComputationKind::Memo,
            label: "doubled",
            line: memo_line,
            dependencies: &[source.id()],
            runs: 3,
        },
    );
    assert_computation_snapshot(
        find_computation(&snapshot, watcher.id())?,
        ExpectedComputation {
            owner: child.id(),
            kind: ComputationKind::Effect,
            label: "watcher",
            line: eff_line,
            dependencies: &[doubled.id()],
            runs: 3,
        },
    );

    Ok(())
}

#[test]
fn graph_snapshot_records_failed_computation_and_removes_disposed_nodes() -> Result<()> {
    let scope = Scope::new()?;
    let (flag, derived, watcher) = scope.run(|| {
        let flag = signal(false)?;
        let derived = memo(move || {
            if flag.get()? {
                Err(ReactiveError::User(String::from("boom")))
            } else {
                Ok(1_u32)
            }
        })?;
        let watcher = effect(move || {
            let _ = derived.get()?;
            Ok(())
        })?;
        Ok((flag, derived, watcher))
    })?;

    assert!(matches!(flag.set(true), Err(ReactiveError::User(_))));
    let failed_snapshot = graph_snapshot()?;
    let derived_snap = failed_snapshot
        .computations
        .iter()
        .find(|entry| entry.id == derived.id())
        .ok_or(ReactiveError::Disposed)?;
    assert!(derived_snap.failed);
    assert_eq!(derived_snap.runs, 2);

    watcher.dispose()?;
    assert!(matches!(
        watcher.set_label("stale"),
        Err(ReactiveError::Disposed)
    ));
    let after_watcher = graph_snapshot()?;
    assert!(
        !after_watcher
            .computations
            .iter()
            .any(|c| c.id == watcher.id())
    );

    let old_signal_id = flag.id();
    scope.dispose()?;
    assert!(matches!(
        flag.set_label("stale"),
        Err(ReactiveError::Disposed)
    ));
    assert!(matches!(
        derived.set_label("stale"),
        Err(ReactiveError::Disposed)
    ));

    let after_scope = graph_snapshot()?;
    assert!(!after_scope.scopes.iter().any(|s| s.id == scope.id()));
    assert!(!after_scope.signals.iter().any(|s| s.id == old_signal_id));
    assert!(
        !after_scope
            .computations
            .iter()
            .any(|c| c.id == derived.id())
    );

    // Reusing a disposed slot produces a distinct ReactiveNodeId generation.
    let fresh_scope = Scope::new()?;
    let fresh_signal = fresh_scope.run(|| signal(0_u32))?;
    assert_ne!(fresh_signal.id(), old_signal_id);
    Ok(())
}

#[test]
fn trigger_trace_attributes_causing_signals_across_memos_and_batches() -> Result<()> {
    set_trigger_trace(None)?;
    let scope = Scope::new()?;
    let (left, right, derived, watcher) = scope.run(|| {
        let left = signal(1_i32)?;
        left.set_label("left")?;
        let right = signal(10_i32)?;
        right.set_label("right")?;
        let derived = memo(move || Ok(left.get()? + right.get()?))?;
        derived.set_label("sum")?;
        let watcher = effect(move || {
            let _ = derived.get()?;
            Ok(())
        })?;
        watcher.set_label("watcher")?;
        Ok((left, right, derived, watcher))
    })?;

    set_trigger_trace(Some(32))?;
    left.set(2)?;
    let events = take_trigger_trace()?;
    assert_eq!(events.len(), 3);
    assert_eq!(events[0].kind, TriggerKind::SignalWrite);
    assert_eq!(events[0].target, left.id());
    assert_eq!(events[0].label.as_deref(), Some("left"));
    assert!(events[0].causes.is_empty());

    assert_eq!(events[1].kind, TriggerKind::MemoRun);
    assert_eq!(events[1].target, derived.id());
    assert_eq!(events[1].label.as_deref(), Some("sum"));
    assert_eq!(events[1].causes, vec![left.id()]);

    assert_eq!(events[2].kind, TriggerKind::EffectRun);
    assert_eq!(events[2].target, watcher.id());
    assert_eq!(events[2].label.as_deref(), Some("watcher"));
    assert_eq!(events[2].causes, vec![left.id()]);

    // Batched writes attribute both signals without duplicates.
    batch(|| {
        left.set(3)?;
        left.set(4)?;
        right.set(20)?;
        Ok(())
    })?;
    let batch_events = take_trigger_trace()?;
    let memo_event = batch_events
        .iter()
        .find(|event| event.kind == TriggerKind::MemoRun && event.target == derived.id())
        .ok_or(ReactiveError::Disposed)?;
    assert_eq!(memo_event.causes, vec![left.id(), right.id()]);

    let eff_event = batch_events
        .iter()
        .find(|event| event.kind == TriggerKind::EffectRun && event.target == watcher.id())
        .ok_or(ReactiveError::Disposed)?;
    assert_eq!(eff_event.causes, vec![left.id(), right.id()]);

    set_trigger_trace(None)?;
    Ok(())
}

#[test]
fn trace_toggle_preserves_batched_subscriber_order_and_shared_causes() -> Result<()> {
    let scope = Scope::new()?;
    scope.run(|| {
        let source = signal(0)?;
        let other = signal(0)?;
        let left = memo(move || Ok(source.get()? + 1))?;
        let right = memo(move || Ok(source.get()? + other.get()?))?;
        let sum = memo(move || Ok(left.get()? + right.get()?))?;
        let runs = Rc::new(RefCell::new(Vec::new()));
        for index in 0..3 {
            let runs = Rc::clone(&runs);
            effect(move || {
                runs.borrow_mut().push((index, source.get()?, sum.get()?));
                Ok(())
            })?;
        }
        for (n, capacity) in [(1, None), (2, Some(32)), (3, None)] {
            runs.borrow_mut().clear();
            set_trigger_trace(capacity)?;
            batch(|| {
                source.set(n)?;
                other.set(n)?;
                source.set(n)
            })?;
            let expected = 3 * n + 1;
            assert_eq!(
                *runs.borrow(),
                [(0, n, expected), (1, n, expected), (2, n, expected)]
            );
            let events = take_trigger_trace()?;
            if capacity.is_some() {
                let observers: Vec<_> = events
                    .iter()
                    .filter(|e| e.kind == TriggerKind::EffectRun)
                    .collect();
                assert_eq!(observers.len(), 3);
                for event in observers {
                    assert_eq!(event.causes, [source.id(), other.id()]);
                }
            } else {
                assert!(events.is_empty());
            }
        }
        Ok(())
    })
}

#[test]
fn trigger_trace_enforces_ring_capacity_and_records_nothing_when_disabled() -> Result<()> {
    set_trigger_trace(None)?;
    let scope = Scope::new()?;
    let counter = scope.run(|| {
        let counter = signal(0_u32)?;
        counter.set_label("counter")?;
        Ok(counter)
    })?;

    // Disabled by default: nothing recorded.
    counter.set(1)?;
    counter.set(2)?;
    assert!(take_trigger_trace()?.is_empty());

    // Bounded ring retains only the newest `capacity` events.
    set_trigger_trace(Some(3))?;
    for next in 3..=8 {
        counter.set(next)?;
    }
    let bounded = take_trigger_trace()?;
    assert_eq!(bounded.len(), 3);
    assert_eq!(bounded[0].sequence, 3);
    assert_eq!(bounded[1].sequence, 4);
    assert_eq!(bounded[2].sequence, 5);
    assert!(take_trigger_trace()?.is_empty());

    // Zero capacity disables tracing and clears buffered events.
    counter.set(9)?;
    set_trigger_trace(Some(0))?;
    assert!(take_trigger_trace()?.is_empty());
    counter.set(10)?;
    assert!(take_trigger_trace()?.is_empty());

    // Disabling with `None` clears buffered events and stops recording.
    set_trigger_trace(Some(4))?;
    counter.set(11)?;
    set_trigger_trace(None)?;
    assert!(take_trigger_trace()?.is_empty());
    counter.set(12)?;
    assert!(take_trigger_trace()?.is_empty());

    Ok(())
}

#[test]
fn trigger_trace_attributes_cascading_effect_writes_and_shrinks_capacity() -> Result<()> {
    set_trigger_trace(None)?;
    let scope = Scope::new()?;
    let (source, mirror, bridge, sink) = scope.run(|| {
        let source = signal(0_i32)?;
        let mirror = signal(0_i32)?;
        let bridge = effect(move || {
            let value = source.get()?;
            mirror.set_if_changed(value * 10)?;
            Ok(())
        })?;
        let sink = effect(move || {
            let _ = mirror.get()?;
            Ok(())
        })?;
        Ok((source, mirror, bridge, sink))
    })?;

    set_trigger_trace(Some(16))?;
    source.set(5)?;
    let events = take_trigger_trace()?;
    assert_eq!(events.len(), 4);
    assert_eq!(events[0].kind, TriggerKind::SignalWrite);
    assert_eq!(events[0].target, source.id());
    assert!(events[0].causes.is_empty());

    assert_eq!(events[1].kind, TriggerKind::EffectRun);
    assert_eq!(events[1].target, bridge.id());
    assert_eq!(events[1].causes, vec![source.id()]);

    assert_eq!(events[2].kind, TriggerKind::SignalWrite);
    assert_eq!(events[2].target, mirror.id());
    assert_eq!(events[2].causes, vec![source.id()]);

    assert_eq!(events[3].kind, TriggerKind::EffectRun);
    assert_eq!(events[3].target, sink.id());
    assert_eq!(events[3].causes, vec![mirror.id()]);

    // Shrinking an active ring drops oldest buffered events.
    source.set(6)?;
    set_trigger_trace(Some(2))?;
    let shrunk = take_trigger_trace()?;
    assert_eq!(shrunk.len(), 2);
    assert_eq!(shrunk[0].target, mirror.id());
    assert_eq!(shrunk[1].target, sink.id());

    set_trigger_trace(None)?;
    Ok(())
}
