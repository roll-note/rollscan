//! Where the positives go and as what, asked when Save is pressed: the folder, TIFF on 16
//! or 8 bits or JPEG at a quality, each kept for next time.
use std::path::PathBuf;

use gpui_kit::assets::IconName;
use gpui_kit::base::SelectableText;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::radio::Radio;
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde_json::json;

use super::room::plural;
use super::{ConvertView, short_path};
use crate::app::tips::Tip as _;
use crate::app::{alert, prefs};
use crate::darkroom::positive_path;
use crate::negative::FileType;

const JPEG_QUALITY: u8 = 90;

/// What the Save dialog asks.
pub struct SaveDialog {
    convert: WeakEntity<ConvertView>,
    ids: Vec<u64>,
    /// The RAW files' names, in the order of `ids`.
    names: Vec<String>,
    folder: PathBuf,
    kind: FileType,
    /// JPEG's, kept while a TIFF is picked.
    quality: u8,
    quality_bar: Entity<SliderState>,
    _quality_moved: Subscription,
}

impl SaveDialog {
    /// Picks another folder, the system's dialog starting nowhere in particular.
    fn pick_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Save here".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let folder = match picked.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) | Err(_) => None,
                Ok(Err(e)) => {
                    let _ = cx.update(|window, cx| {
                        alert::error(format!("Can't open the folder picker: {e}"), window, cx)
                    });
                    None
                }
            };
            if let Some(folder) = folder {
                let _ = this.update(cx, |this, cx| {
                    this.folder = folder;
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        prefs::set("save-folder", json!(self.folder));
        prefs::set("save-type", json!(type_key(self.kind)));
        prefs::set("jpeg-quality", json!(self.quality));
        let (ids, folder, kind) = (self.ids.clone(), self.folder.clone(), self.kind);
        let _ = self.convert.update(cx, |convert, cx| {
            convert.save(ids, folder, kind, window, cx)
        });
        window.close_dialog(cx);
    }
}

fn type_key(kind: FileType) -> &'static str {
    match kind {
        FileType::Tiff16 => "tiff16",
        FileType::Tiff8 => "tiff8",
        FileType::Jpeg(_) => "jpeg",
    }
}

/// The file type and JPEG quality picked last time: a 16-bit TIFF at first.
fn remembered() -> (FileType, u8) {
    let quality = prefs::get("jpeg-quality")
        .and_then(|q| q.as_u64())
        .map_or(JPEG_QUALITY, |q| q.clamp(1, 100) as u8);
    let kind = match prefs::get("save-type").as_ref().and_then(|t| t.as_str()) {
        Some("tiff8") => FileType::Tiff8,
        Some("jpeg") => FileType::Jpeg(quality),
        _ => FileType::Tiff16,
    };
    (kind, quality)
}

/// What is said of the files already there under the names about to be used.
fn replaced_line(count: usize, replaced: usize) -> Option<String> {
    match replaced {
        0 => None,
        1 if count == 1 => {
            Some("A file of that name is there already: it will be replaced.".into())
        }
        1 => Some("One of these files is there already: it will be replaced.".into()),
        n if n == count => Some(format!(
            "All {n} files are there already: they will be replaced."
        )),
        n => Some(format!(
            "{n} of these files are there already: they will be replaced."
        )),
    }
}

impl Render for SaveDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().colors;
        let mono = cx.theme().mono_font_family.clone();
        let legend = |text: &'static str| {
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(SelectableText::new(text, text))
        };
        let note = |id: &'static str, text: &'static str| {
            div()
                .pl_6()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(SelectableText::new(id, text))
        };
        let kind = self.kind;
        let jpeg = matches!(kind, FileType::Jpeg(_));
        let quality = self.quality;
        let choice = |id: &'static str, label: &'static str, to: FileType| {
            Radio::new(id)
                .label(label)
                .checked(type_key(kind) == type_key(to))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.kind = match to {
                        FileType::Jpeg(_) => FileType::Jpeg(this.quality),
                        other => other,
                    };
                    cx.notify();
                }))
        };
        let folder = self.folder.to_string_lossy().into_owned();
        let replaced = self
            .names
            .iter()
            .filter(|name| positive_path(&self.folder, name, kind).exists())
            .count();
        let example = self
            .names
            .first()
            .and_then(|name| {
                positive_path(&self.folder, name, kind)
                    .file_name()
                    .map(|f| f.to_string_lossy().into_owned())
            })
            .unwrap_or_default();
        let n = self.ids.len();
        v_flex()
            .gap_3()
            .child(legend("Folder"))
            .child(
                h_flex()
                    .gap_3()
                    .child(
                        div()
                            .id("save-folder")
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .font_family(mono)
                            .tip(folder.clone())
                            .child(SelectableText::new("save-folder-path", short_path(&folder))),
                    )
                    .child(
                        Button::new("save-browse")
                            .outline()
                            .small()
                            .icon(IconName::FolderOpen)
                            .label("Choose…")
                            .on_click(
                                cx.listener(|this, _, window, cx| this.pick_folder(window, cx)),
                            ),
                    ),
            )
            .child(div().pt_2().child(legend("File type")))
            .child(choice("save-tiff16", "TIFF, 16 bits", FileType::Tiff16))
            .child(note(
                "save-tiff16-note",
                "Every tone the conversion made, to edit further. The largest file.",
            ))
            .child(choice("save-tiff8", "TIFF, 8 bits", FileType::Tiff8))
            .child(note(
                "save-tiff8-note",
                "Half the size, as many tones as a screen shows.",
            ))
            .child(choice("save-jpeg", "JPEG", FileType::Jpeg(quality)))
            .child(note(
                "save-jpeg-note",
                "Small, to share. Some detail is lost, more as the quality goes down.",
            ))
            .when(jpeg, |dialog| {
                dialog.child(
                    h_flex()
                        .pl_6()
                        .gap_3()
                        .text_sm()
                        .child(SelectableText::new("save-quality-label", "Quality"))
                        .child(div().flex_1().child(
                            Slider::new(&self.quality_bar).accessibility_label("JPEG quality"),
                        ))
                        .child(
                            div()
                                .w(px(32.))
                                .text_right()
                                .font_family(cx.theme().mono_font_family.clone())
                                .child(SelectableText::new("save-quality", quality.to_string())),
                        ),
                )
            })
            .child(
                v_flex()
                    .pt_2()
                    .gap_1()
                    .text_xs()
                    .child(
                        div()
                            .text_color(theme.muted_foreground)
                            .child(SelectableText::new(
                                "save-named",
                                format!(
                                    "Named after the RAW file, as shown on the screen: {example}"
                                ),
                            )),
                    )
                    .when_some(replaced_line(self.names.len(), replaced), |notes, line| {
                        notes.child(
                            div()
                                .text_color(theme.warning)
                                .child(SelectableText::new("save-replaced", line)),
                        )
                    }),
            )
            .child(
                h_flex()
                    .pt_3()
                    .gap_3()
                    .justify_end()
                    .child(
                        Button::new("save-cancel")
                            .ghost()
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("save-go")
                            .primary()
                            .icon(IconName::Save)
                            .label(if n > 1 {
                                format!("Save {}", plural(n, "positive"))
                            } else {
                                "Save".to_string()
                            })
                            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                    ),
            )
    }
}

impl ConvertView {
    /// Asks where to save `ids` and as what, then saves them.
    pub(super) fn open_save(&mut self, ids: Vec<u64>, window: &mut Window, cx: &mut Context<Self>) {
        if self.room.busy || ids.is_empty() {
            return;
        }
        let names: Vec<String> = ids
            .iter()
            .filter_map(|id| self.room.negative(*id))
            .map(|n| n.name.clone())
            .collect();
        let title: SharedString = match names.as_slice() {
            [name] => format!("Save the positive of {name}"),
            _ => format!("Save {}", plural(names.len(), "positive")),
        }
        .into();
        // the folder used last, or the scans' at first
        let folder = prefs::get("save-folder")
            .and_then(|f| f.as_str().map(PathBuf::from))
            .unwrap_or_else(|| crate::settings::expand_user(&self.out_dir(cx)));
        let (kind, quality) = remembered();
        let convert = cx.entity().downgrade();
        let dialog = cx.new(|cx| {
            let quality_bar = cx.new(|_| {
                SliderState::new()
                    .min(1.)
                    .max(100.)
                    .step(1.)
                    .default_value(quality as f32)
            });
            let _quality_moved =
                cx.subscribe(&quality_bar, |this: &mut SaveDialog, _, event, cx| {
                    let SliderEvent::Change(value) = event else {
                        return;
                    };
                    this.quality = value.start().round().clamp(1., 100.) as u8;
                    if let FileType::Jpeg(_) = this.kind {
                        this.kind = FileType::Jpeg(this.quality);
                    }
                    cx.notify();
                });
            SaveDialog {
                convert,
                ids,
                names,
                folder,
                kind,
                quality,
                quality_bar,
                _quality_moved,
            }
        });
        window.open_dialog(cx, move |d, _, _| {
            d.title(title.clone()).w(px(520.)).child(dialog.clone())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::replaced_line;

    #[test]
    fn files_about_to_be_replaced_are_counted_against_those_saved() {
        assert_eq!(replaced_line(3, 0), None);
        assert!(
            replaced_line(1, 1)
                .unwrap()
                .starts_with("A file of that name")
        );
        assert!(replaced_line(3, 1).unwrap().starts_with("One of these"));
        assert!(replaced_line(3, 3).unwrap().starts_with("All 3 files"));
        assert!(replaced_line(3, 2).unwrap().starts_with("2 of these"));
    }
}
