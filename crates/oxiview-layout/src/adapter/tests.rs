use super::*;

#[test]
fn checked_id_exhaustion_discards_staged_allocations_for_both_adapters() -> Result<(), LayoutError>
{
    #[derive(Default)]
    struct Tree {
        children: Vec<usize>,
        published: Vec<usize>,
    }

    impl LayoutTree for Tree {
        type NodeId = usize;

        fn children(&self, id: usize) -> &[usize] {
            if id == 0 { &self.children } else { &[] }
        }

        fn layout_input(&self, _id: usize) -> LayoutInput {
            LayoutInput::default()
        }

        fn set_layout(&mut self, id: usize, _layout: LayoutBox) {
            self.published.push(id);
        }
    }

    let viewport = Size::new(200.0, 100.0);
    for sparse in [false, true] {
        let compute = |engine: &mut IncrementalTaffyLayout<_>, tree: &mut Tree, changes: &_| {
            if sparse {
                engine.compute(tree, 0, viewport, changes)
            } else {
                engine.layout.compute(tree, 0, viewport)
            }
        };
        let mut engine = IncrementalTaffyLayout::default();
        let mut tree = Tree::default();
        compute(&mut engine, &mut tree, &HashMap::new())?;
        engine.layout.next_identity = usize::MAX - 1;
        tree.published.clear();
        tree.children = vec![1, 2];
        let mut changes = HashMap::from([0, 1, 2].map(|id| {
            (
                id,
                LayoutChange::Update {
                    parent: (id != 0).then_some(0),
                    style: true,
                    children: true,
                },
            )
        }));
        assert!(matches!(
            compute(&mut engine, &mut tree, &changes),
            Err(LayoutError::CacheExhausted)
        ));
        assert!(tree.published.is_empty());
        assert_eq!(engine.cached_node_count(), 1);
        assert_eq!(engine.layout.next_identity, usize::MAX - 1);

        tree.children.pop();
        changes.remove(&2);
        compute(&mut engine, &mut tree, &changes)?;
        assert_eq!(
            engine.layout.ids.get(&1),
            Some(&NodeId::from(usize::MAX - 1))
        );
        assert_eq!(engine.layout.next_identity, usize::MAX);
        assert!(tree.published.contains(&1));
    }
    Ok(())
}
