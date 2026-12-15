//! Verifies reactive introspection exports through the public `oxiview::reactive` facade.

use oxiview::reactive::{
    ComputationKind, GraphSnapshot, ReactiveError, ReactiveNodeId, Scope, TriggerEvent,
    TriggerKind, effect, graph_snapshot, memo, set_trigger_trace, signal, take_trigger_trace,
};

#[test]
fn facade_reactive_module_exports_introspection_and_trigger_trace() -> Result<(), ReactiveError> {
    let scope = Scope::new()?;
    let (source, doubled, watcher) = scope.run(|| {
        let source = signal(1_i32)?;
        source.set_label("source")?;
        let doubled = memo(move || Ok(source.get()? * 2))?;
        doubled.set_label("doubled")?;
        let watcher = effect(move || {
            let _ = doubled.get()?;
            Ok(())
        })?;
        watcher.set_label("watcher")?;
        Ok((source, doubled, watcher))
    })?;

    set_trigger_trace(Some(8))?;
    source.set(4)?;

    let snapshot: GraphSnapshot = graph_snapshot()?;
    let source_id: ReactiveNodeId = source.id();
    let doubled_id: ReactiveNodeId = doubled.id();
    let watcher_id: ReactiveNodeId = watcher.id();

    assert!(snapshot.signals.iter().any(|sig| sig.id == source_id));
    assert!(snapshot.computations.iter().any(|comp| {
        comp.id == doubled_id
            && comp.kind == ComputationKind::Memo
            && comp.dependencies == vec![source_id]
    }));
    assert!(snapshot.computations.iter().any(|comp| {
        comp.id == watcher_id
            && comp.kind == ComputationKind::Effect
            && comp.dependencies == vec![doubled_id]
    }));

    let trace: Vec<TriggerEvent> = take_trigger_trace()?;
    assert_eq!(trace.len(), 3);
    assert_eq!(trace[0].kind, TriggerKind::SignalWrite);
    assert_eq!(trace[1].kind, TriggerKind::MemoRun);
    assert_eq!(trace[2].kind, TriggerKind::EffectRun);
    assert_eq!(trace[2].causes, vec![source_id]);

    set_trigger_trace(None)?;
    Ok(())
}
