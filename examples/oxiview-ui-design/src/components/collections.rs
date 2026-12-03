//! Scroll-driven reconciliation for the list and table versions of the record browser.
use crate::{i18n::Locale, ui::*};
use oxiview::style::{LayoutPatch, Position};
use oxiview::{
    RowOrderChange, ScrollArea, Segmented, Signal, Size, TableColumn, TableViewport, VirtualList,
    VirtualTable, node,
};
use std::{cell::Cell, rc::Rc};

pub(super) fn demo(l: Locale) -> Ui {
    let table = state(false)?;
    let first = state(1usize)?;
    Ok(col(9.)
        .child(
            Segmented::new(
                table,
                false,
                l.tr("List", "虚拟列表"),
                true,
                l.tr("Table", "虚拟表格"),
            )
            .selection_view("Collection", font(TypeRole::LabelLg))?
            .w(204.),
        )
        .child(changing(
            move || table.get(),
            move |table| {
                if table {
                    table_view(first, l)
                } else {
                    list_view(first, l)
                }
            },
        ))
        .child(live(move || {
            Ok(match l {
                Locale::En => format!("First visible record: {:04}    /    5,000", first.get()?),
                Locale::Zh => format!("首条可见记录：#{:04}    /    共 5,000 条", first.get()?),
            })
        })))
}

fn list_view(first: Signal<usize>, l: Locale) -> Ui {
    let area = ScrollArea::default();
    let mut list = VirtualList::new(30., 2).map_err(err)?;
    list.set_rows(1..=5000).map_err(err)?;
    let asset_label = l.tr("Design asset", "设计资产条目");
    let draft = l.tr("Draft", "草稿");
    let published = l.tr("Published", "已发布");
    let v = node().on_setup(move |tree, id| {
        tree.set_scroll_content_extent(id, Size::new(0., list.total_height()))?;
        tree.add_scroll_listener(id, move |s, t| {
            first
                .set_if_changed(1 + (s.offset.y() / 30.) as usize)
                .map_err(err)?;
            list.reconcile(t, id, s.offset.y(), s.viewport, |r| {
                row(16.)
                    .h(30.)
                    .pad(0., 10.)
                    .child(centered_label(
                        &format!("{:04}", r.key),
                        TypeRole::TabularSm,
                    ))
                    .child(centered_label(asset_label, TypeRole::BodyMd).theme_type("secondary"))
                    .child(badge(if r.key % 3 == 0 { draft } else { published }))
            })
            .map_err(err)?;
            Ok(())
        })
    });
    Ok(area.virtual_vertical("5,000 records", v)?.h(160.))
}

fn table_view(first: Signal<usize>, l: Locale) -> Ui {
    let mut table = VirtualTable::new(30., 24., 2, 0).map_err(err)?;
    table
        .set_columns(
            [124., 224., 116.]
                .into_iter()
                .enumerate()
                .map(|(i, width)| TableColumn {
                    key: i as u64,
                    width,
                }),
        )
        .map_err(err)?;
    table
        .set_rows(1..=5000, 0, RowOrderChange::DataUpdate)
        .map_err(err)?;
    let header = Rc::new(Cell::new(None));
    let handle = header.clone();
    let top = node()
        .h(24.)
        .theme_type("sample")
        .style_patch(patch(LayoutPatch {
            position: Some(Position::Relative),
            ..Default::default()
        }))
        .on_mount(move |id| handle.set(Some(id)));
    let area = ScrollArea::default();
    let cols = [
        l.tr("Record", "编号"),
        l.tr("Asset", "资产名称"),
        l.tr("State", "状态"),
    ];
    let published = l.tr("Published", "已发布");
    let body = node().on_setup(move |tree, id| {
        let head = header.get().ok_or(oxiview::UiError::StaleNode)?;
        tree.set_scroll_content_extent(id, table.total_size())?;
        tree.add_scroll_listener(id, move |s, t| {
            first
                .set_if_changed(1 + (s.offset.y() / 30.) as usize)
                .map_err(err)?;
            table
                .reconcile(
                    t,
                    id,
                    head,
                    TableViewport {
                        offset: s.offset,
                        size: s.viewport,
                    },
                    |item| {
                        let value = match item.row {
                            None => cols[item.column_index].to_owned(),
                            Some((key, _)) => match item.column {
                                0 => format!("{key:04}"),
                                1 => match l {
                                    Locale::En => format!("Design asset {key}"),
                                    Locale::Zh => format!("设计资产 #{key}"),
                                },
                                _ => published.into(),
                            },
                        };
                        centered_label(&value, TypeRole::LabelSm).pad(3., 8.)
                    },
                )
                .map_err(err)?;
            Ok(())
        })
    });
    Ok(col(0.)
        .child(top)
        .child(area.virtual_vertical("Asset table", body)?.h(140.)))
}
