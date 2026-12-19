//! Profile-only file labels and live saved filters. No shell writes, ADS or indexing.
use super::Explorer;
use crate::{a11y::A11yExt as _, settings::SettingsStore, theme, workspace::TooltipBelowExt as _};
use arke_core::{
    Entry,
    filter::{NameHits, filter_by_query},
    index_query::Query,
};
use gpui::{AnyElement, App, ClickEvent, Context, Window, div, prelude::*};
use rust_i18n::t;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};

type Labels = BTreeMap<PathBuf, BTreeMap<String, u8>>;
#[derive(Default, Debug, Clone, PartialEq)]
pub(crate) struct LabelsByFolder(Arc<Labels>);
impl serde::Serialize for LabelsByFolder {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        serde::Serialize::serialize(self.0.as_ref(), s)
    }
}
impl<'de> serde::Deserialize<'de> for LabelsByFolder {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Self(Arc::new(serde::Deserialize::deserialize(d)?)))
    }
}
const NAMES: [&str; 5] = ["red", "amber", "green", "blue", "purple"];
impl LabelsByFolder {
    fn toggle(&mut self, dir: PathBuf, items: &[String], bit: u8) {
        let data = Arc::make_mut(&mut self.0);
        let row = data.entry(dir.clone()).or_default();
        let clear = items
            .iter()
            .all(|n| row.get(n).is_some_and(|v| v & bit != 0));
        for name in items {
            let bits = row.entry(name.clone()).or_default();
            if clear {
                *bits &= !bit;
            } else {
                *bits |= bit;
            }
            if *bits == 0 {
                row.remove(name);
            }
        }
        if row.is_empty() {
            data.remove(&dir);
        }
    }
}

pub(super) struct Tagged(LabelsByFolder, PathBuf, u8);
impl Tagged {
    pub(super) fn take(query: &mut Query, folder: &Path, cx: &App) -> Option<Self> {
        let (word, rest) = query.text.split_once(' ').unwrap_or((&query.text, ""));
        let tag = word.strip_prefix("tag:")?;
        let i = NAMES.iter().position(|v| v.eq_ignore_ascii_case(tag))?;
        query.text = rest.to_owned();
        Some(Self(
            SettingsStore::try_global(cx)?
                .read(cx)
                .settings
                .finder_labels
                .clone(),
            folder.to_owned(),
            1 << i,
        ))
    }
    pub(super) fn filter(self, items: &[Entry], query: &Query, similar: bool) -> NameHits {
        let Some(labels) = self.0.0.get(&self.1) else {
            return NameHits::default();
        };
        let entries = items
            .iter()
            .filter(|e| {
                labels
                    .get(e.name.as_ref())
                    .is_some_and(|mask| mask & self.2 != 0)
            })
            .cloned()
            .collect::<Vec<_>>();
        filter_by_query(&entries, query, similar).unwrap_or(NameHits {
            entries,
            similar: 0,
        })
    }
}
impl Explorer {
    pub(super) fn finder_dots(&self, e: &Entry, cx: &App) -> Option<gpui::Div> {
        if !theme::finder() {
            return None;
        }
        let store = SettingsStore::try_global(cx)?;
        let labels = &store.read(cx).settings.finder_labels.0;
        if labels.is_empty() {
            return None;
        }
        let mask = *labels.get(self.current_path()?)?.get(e.name.as_ref())?;
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(theme::s_2())
                .pr(theme::s_4())
                .children((0..5).filter(move |i| mask & (1 << i) != 0).map(|i| {
                    div()
                        .size(theme::s_8())
                        .rounded(theme::R_FULL)
                        .bg(theme::tag_color(i))
                })),
        )
    }
    fn toggle_label(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(dir) = self.current_path().map(Path::to_owned) else {
            return;
        };
        if self.search.mode || self.selection.is_empty() {
            return;
        }
        let names = self
            .selection
            .names()
            .map(ToString::to_string)
            .collect::<Vec<_>>();
        SettingsStore::global(cx).update(cx, |st, cx| {
            st.update(move |s| s.finder_labels.toggle(dir, &names, 1 << i), cx)
        });
        self.filter.clear();
        self.ensure_filtered(cx);
        self.resolve_cursor();
        cx.notify();
    }
    pub(crate) fn finder_sidebar(&self, view: &gpui::Entity<Self>, cx: &App) -> Option<AnyElement> {
        let dir = self.current_path()?;
        let store = SettingsStore::try_global(cx)?;
        let settings = &store.read(cx).settings;
        let saved = settings
            .finder_queries
            .get(dir)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let labels = settings.finder_labels.0.get(dir);
        let first = self.selection.names().next();
        let mask = first
            .and_then(|n| labels?.get(n.as_ref()))
            .copied()
            .unwrap_or_default();
        let eligible = !self.search.mode && !self.selection.is_empty();
        let panel = div()
            .flex()
            .flex_none()
            .flex_col()
            .mx(theme::s_4())
            .mt(theme::s_12())
            .mb(theme::s_8())
            .text_size(theme::fs_12())
            .text_color(theme::text_muted());
        let mut searches = div().flex().flex_none().flex_col();
        let query = self.query.trim().to_owned();
        if !self.search.mode && !query.is_empty() && !saved.contains(&query) && saved.len() < 8 {
            let dir = dir.to_owned();
            let affected = view.clone();
            searches = searches.child(
                div()
                    .id("save-query")
                    .a11y_button(t!("finder.save"))
                    .h(theme::scaled_px(26.))
                    .rounded(theme::r_8())
                    .flex()
                    .items_center()
                    .pl(theme::s_8())
                    .cursor_pointer()
                    .hover(|s| s.bg(theme::wash()))
                    .child(t!("finder.save").to_string())
                    .on_click(move |_, _, cx| {
                        let q = query.clone();
                        let dir = dir.to_owned();
                        SettingsStore::global(cx).update(cx, |st, cx| {
                            st.update(
                                move |s| {
                                    let v = s.finder_queries.entry(dir).or_default();
                                    if !v.contains(&q) {
                                        v.push(q);
                                    }
                                },
                                cx,
                            )
                        });
                        affected.update(cx, |_, cx| cx.notify());
                    }),
            );
        }
        for (i, q) in saved.iter().cloned().enumerate() {
            let v = view.clone();
            let dir = dir.to_owned();
            let affected = view.clone();
            let remove = q.clone();
            searches = searches.child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme::s_4())
                    .child(
                        div()
                            .id(("saved-filter", i))
                            .flex_1()
                            .min_w_0()
                            .cursor_pointer()
                            .rounded(theme::r_8())
                            .px(theme::s_8())
                            .py(theme::s_4())
                            .truncate()
                            .text_color(theme::text())
                            .hover(|s| s.bg(theme::wash()))
                            .a11y_button(q.clone())
                            .child(q.clone())
                            .on_click(move |_, w, cx| {
                                v.update(cx, |this, cx| this.local_query(q.clone(), w, cx))
                            }),
                    )
                    .child(
                        div()
                            .id(("remove-filter", i))
                            .size(theme::scaled_px(22.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(theme::R_FULL)
                            .hover(|s| s.bg(theme::wash()))
                            .cursor_pointer()
                            .a11y_button(t!("finder.forget"))
                            .tooltip_below(t!("finder.forget"))
                            .child(
                                gpui::svg()
                                    .path(crate::assets::Icon::Close.path())
                                    .size(theme::s_12()),
                            )
                            .on_click(move |_, _, cx| {
                                SettingsStore::global(cx).update(cx, |st, cx| {
                                    st.update(
                                        |s| {
                                            if let Some(v) = s.finder_queries.get_mut(&dir) {
                                                v.retain(|q| q != &remove);
                                                if v.is_empty() {
                                                    s.finder_queries.remove(&dir);
                                                }
                                            }
                                        },
                                        cx,
                                    )
                                });
                                affected.update(cx, |_, cx| cx.notify());
                            }),
                    ),
            );
        }
        let colors = [
            t!("accent.red"),
            t!("accent.amber"),
            t!("accent.green"),
            t!("accent.blue"),
            t!("accent.purple"),
        ];
        let row = div()
            .flex()
            .flex_col()
            .children(colors.into_iter().enumerate().map(|(i, name)| {
                let view = view.clone();
                let filter = format!("tag:{}", NAMES[i]);
                let tip = format!("{} · {}", name, t!("finder.tag_tip"));
                div()
                    .id(("finder-label", i))
                    .a11y_button(tip.clone())
                    .h(theme::scaled_px(37.))
                    .w_full()
                    .pl(theme::scaled_px(13.))
                    .gap(theme::s_12())
                    .rounded(theme::r_8())
                    .text_size(theme::scaled_px(15.))
                    .text_color(theme::text())
                    .when(self.query == filter, |d| {
                        d.bg(theme::wash_strong()).font_weight(theme::FW_STRONG)
                    })
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .hover(|s| s.bg(theme::wash_strong()))
                    .tooltip_below(tip)
                    .child(
                        div()
                            .size(theme::scaled_px(20.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .border_1()
                            .rounded(theme::R_FULL)
                            .border_color(
                                if eligible && mask & (1 << i) != 0 || self.query == filter {
                                    theme::text()
                                } else {
                                    theme::clear()
                                },
                            )
                            .child(
                                div()
                                    .rounded(theme::R_FULL)
                                    .size(theme::scaled_px(14.))
                                    .bg(theme::tag_color(i)),
                            ),
                    )
                    .child(name.to_string())
                    .on_click(move |event: &ClickEvent, w, cx| {
                        view.update(cx, |this, cx| {
                            if eligible && event.modifiers().control {
                                this.toggle_label(i, cx);
                            } else {
                                this.local_query(
                                    if this.query == filter {
                                        String::new()
                                    } else {
                                        filter.clone()
                                    },
                                    w,
                                    cx,
                                );
                            }
                        })
                    })
            }));
        Some(
            panel
                .child(
                    div()
                        .pl(theme::s_8())
                        .font_weight(theme::FW_STRONG)
                        .text_size(theme::fs_14())
                        .text_color(theme::text_muted())
                        .child(t!("finder.tags").to_string()),
                )
                .child(row)
                .child(searches)
                .into_any_element(),
        )
    }
    fn local_query(&mut self, q: String, w: &mut Window, cx: &mut Context<Self>) {
        self.reset_filter(cx);
        self.write_query(q, None, true, w, cx);
        // A sidebar action should leave arrow navigation in the results.
        w.focus(&self.list_focus, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn label_sets_are_independent_and_reversible() {
        let mut labels = LabelsByFolder::default();
        let dir = PathBuf::from("Demo");
        let names = vec!["a".to_owned(), "b".to_owned()];
        labels.toggle(dir.clone(), &names, 1);
        labels.toggle(dir.clone(), &names[..1], 2);
        let previous = labels.clone();
        labels.toggle(dir.clone(), &names, 1);
        assert_eq!(previous.0[&dir]["a"], 3);
        assert_eq!(labels.0[&dir]["a"], 2);
        assert!(!labels.0[&dir].contains_key("b"));
        let json = serde_json::to_string(&labels).unwrap();
        assert_eq!(
            serde_json::from_str::<LabelsByFolder>(&json).unwrap(),
            labels
        );
        labels.toggle(dir, &names[..1], 2);
        assert!(labels.0.is_empty());
    }
}
