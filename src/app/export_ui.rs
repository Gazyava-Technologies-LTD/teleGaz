//! Окно выбирает место один раз, даже если в очереди ещё есть работа.
//! Запоминаем вкладки при нажатии, а тексты читаем перед записью. Так
//! пользователь успевает поправить первые расшифровки, пока готовятся остальные.
use super::*;
use crate::batch_export::{self, TextFile};
use std::collections::HashMap;

pub(super) struct ExportPlan {
    ids: Vec<usize>,
    path: PathBuf,
    zip: bool,
}

fn zip_path(path: PathBuf) -> PathBuf {
    if path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("zip"))
    {
        return path;
    }
    // «Собрание 12.06» должно стать «Собрание 12.06.zip».
    let mut name = path.into_os_string();
    name.push(".zip");
    name.into()
}

/// Возвращаем None до окончания всех выбранных заданий, в том числе
/// поставленных на паузу. Закрытые и неудачные вкладки считаем пропусками.
fn ready_ids<'a>(
    ids: &[usize],
    current: impl Iterator<Item = (usize, &'a TabState)>,
) -> Option<Vec<usize>> {
    let states: HashMap<_, _> = current.collect();
    let mut ready = Vec::new();
    for &id in ids {
        match states.get(&id) {
            Some(TabState::Queued | TabState::Running) => return None,
            Some(TabState::Ready) => ready.push(id),
            Some(TabState::Failed(_)) | None => {}
        }
    }
    Some(ready)
}

/// В A/B берём вариант каждой вкладки, а не общую настройку панели.
/// Пустая расшифровка тоже даёт TXT с именем исходного аудио.
fn snapshot(ids: &[usize], history: &[Entry]) -> (Vec<(usize, usize)>, Vec<TextFile>) {
    let entries: HashMap<_, _> = history.iter().map(|e| (e.id, e)).collect();
    ids.iter()
        .filter_map(|id| {
            let entry = entries.get(id)?;
            let text = entry.results.get(entry.chosen)?.display().to_owned();
            let file = TextFile {
                name: entry.clip.display_name().to_owned(),
                text,
            };
            Some(((*id, entry.chosen), file))
        })
        .unzip()
}

/// Пока шло сохранение, пользователь мог переключиться на другую модель,
/// закрыть вкладку или внести новые правки. Сравниваем именно записанную версию.
fn mark_saved(history: &mut [Entry], keys: Vec<(usize, usize)>, files: Vec<TextFile>) {
    let mut entries: HashMap<_, _> = history.iter_mut().map(|e| (e.id, e)).collect();
    for ((id, index), file) in keys.into_iter().zip(files) {
        if let Some(row) = entries.get_mut(&id).and_then(|e| e.results.get_mut(index))
            && row.display() == file.text
        {
            row.saved = Some(file.text);
        }
    }
}

impl Studio {
    pub(super) fn choose_export(&mut self, zip: bool, _w: &mut Window, cx: &mut Context<Self>) {
        if self.exporting || self.pending_export.is_some() {
            return;
        }
        if !self
            .files
            .iter()
            .any(|f| !matches!(f.state, TabState::Failed(_)))
        {
            self.status = tr("Нет записей для экспорта", "No recordings to export").into();
            return;
        }
        let ids = self.files.iter().map(|f| f.id).collect();
        self.exporting = true;
        let archive = zip.then(|| {
            let root = crate::root();
            let folder = root.join("exports");
            let initial = if folder.is_dir() { &folder } else { &root };
            cx.prompt_for_new_path(initial, Some("teleGaz.zip"))
        });
        let folder = (!zip).then(|| {
            cx.prompt_for_paths(PathPromptOptions {
                files: false,
                directories: true,
                multiple: false,
                prompt: Some(tr("Выбрать папку для TXT", "Choose a folder for TXT files").into()),
            })
        });
        cx.spawn(async move |view, cx| {
            // Обе системные панели могут вернуть отмену или ошибку.
            let answer = match (archive, folder) {
                (Some(pick), _) => pick.await.map(|r| r.map(|path| path.map(zip_path))),
                (_, Some(pick)) => pick
                    .await
                    .map(|r| r.map(|items| items.and_then(|mut p| p.pop()))),
                _ => unreachable!(),
            };
            let _ = view.update(cx, |s, cx| {
                s.exporting = false;
                match answer {
                    Ok(Ok(Some(path))) => {
                        s.pending_export = Some(ExportPlan { ids, path, zip });
                        s.status = tr(
                            "Экспорт начнётся после обработки выбранных записей",
                            "Export will start after the selected recordings are processed",
                        )
                        .into();
                        s.check_export(cx);
                    }
                    Ok(Err(err)) => {
                        s.status = tr_format!(
                            "Не удалось выбрать место сохранения. {err}",
                            "Could not choose a save location. {err}"
                        )
                    }
                    Ok(Ok(None)) | Err(_) => {
                        s.status = tr("Экспорт отменён", "Export canceled").into()
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn cancel_export(&mut self) {
        if self.pending_export.take().is_some() {
            self.status = tr(
                "Запланированный экспорт отменён",
                "Scheduled export canceled",
            )
            .into();
        }
    }

    pub(super) fn check_export(&mut self, cx: &mut Context<Self>) {
        let Some(plan) = self.pending_export.as_ref() else {
            return;
        };
        let Some(ready) = ready_ids(&plan.ids, self.files.iter().map(|f| (f.id, &f.state))) else {
            return;
        };
        // Забираем задание до запуска асинхронной части. Следующее завершение
        // в очереди не сможет второй раз сохранить те же тексты.
        let Some(ExportPlan { ids, path, zip }) = self.pending_export.take() else {
            return;
        };
        self.remember(cx);
        let (keys, files) = snapshot(&ready, &self.history);
        let count = files.len();
        let skipped = ids.len() - count;
        if count == 0 {
            self.status = tr_format!(
                "Нет готовых текстов. Пропущено записей {skipped}",
                "No transcripts ready. Skipped: {skipped}"
            );
            cx.notify();
            return;
        }
        self.exporting = true;
        self.status = tr_format!(
            "Сохранение текстов / {count}",
            "Saving transcripts / {count}"
        );
        cx.notify();
        cx.spawn(async move |view, cx| {
            // ZIP мог появиться уже после выбора пути. Подтверждаем замену
            // по окончательному имени, включая добавленное расширение.
            let replace = zip && path.exists();
            if replace {
                let confirm = view.update_in(cx, |_, w, cx| {
                    w.prompt(
                        PromptLevel::Warning,
                        tr(
                            "Заменить существующий ZIP?",
                            "Replace the existing ZIP file?",
                        ),
                        Some(&path.display().to_string()),
                        &[tr("Отмена", "Cancel"), tr("Заменить", "Replace")],
                        cx,
                    )
                });
                let accepted = match confirm {
                    Ok(answer) => matches!(answer.await, Ok(1)),
                    Err(_) => false,
                };
                if !accepted {
                    let _ = view.update(cx, |s, cx| {
                        s.exporting = false;
                        s.status = tr("Экспорт отменён", "Export canceled").into();
                        cx.notify();
                    });
                    return;
                }
            }
            let Ok(write) = view.update(cx, |_, cx| {
                cx.background_spawn(async move {
                    let result = if zip {
                        batch_export::archive(&path, &files, replace)
                    } else {
                        batch_export::folder(&path, &files).map(|_| ())
                    };
                    (result, files, path)
                })
            }) else {
                return;
            };
            let (result, files, path) = write.await;
            let _ = view.update(cx, |s, cx| {
                s.exporting = false;
                match result {
                    Ok(()) => {
                        s.remember(cx);
                        mark_saved(&mut s.history, keys, files);
                        let skipped = if skipped > 0 {
                            tr_format!(" / пропущено {skipped}", " / skipped {skipped}")
                        } else {
                            String::new()
                        };
                        s.status = tr_format!(
                            "Сохранено TXT {count}{skipped} / {}",
                            "TXT files saved: {count}{skipped} / {}",
                            path.display()
                        );
                    }
                    Err(e) => s.status = tr_format!("Ошибка экспорта / {e}", "Export failed / {e}"),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{Clip, Entry, PathBuf, TabState, mark_saved, ready_ids, snapshot, zip_path};

    #[test]
    fn zip_extension_preserves_dates_and_case() {
        assert_eq!(
            zip_path("Встреча 12.06".into()),
            PathBuf::from("Встреча 12.06.zip")
        );
        assert_eq!(zip_path("Один.ZIP".into()), PathBuf::from("Один.ZIP"));
    }

    #[test]
    fn wait_only_for_requested_tabs_and_preserve_order() {
        use TabState::*;
        // №2 закрыт. №4 с ошибкой. №6 добавлен после клика.
        let ids = [3, 1, 2, 4, 5];
        let tabs = [
            (1, Ready),
            (3, Ready),
            (4, Failed("WAV".into())),
            (6, Running),
        ];
        for state in [Queued, Running] {
            let current = tabs.iter().map(|(i, s)| (*i, s)).chain([(5, &state)]);
            assert!(ready_ids(&ids, current).is_none());
        }
        let current = tabs.iter().map(|(i, s)| (*i, s)).chain([(5, &Ready)]);
        assert_eq!(ready_ids(&ids, current), Some(vec![3, 1, 5]));
        assert_eq!(ready_ids(&ids, std::iter::empty()), Some(vec![]));
    }

    #[test]
    fn edits_and_model_choices_stay_with_their_own_tab() {
        let mut a = Entry::recording(1, Clip::new("А.wav".into(), vec![]), "ru");
        let mut b = Entry::recording(2, Clip::new("Б.wav".into(), vec![]), "ru");
        b.results.push(b.results[0].clone());
        b.results[1].edited = Some("Правка".into());
        b.chosen = 1;
        let (keys, files) = snapshot(&[2, 1], &[a.clone(), b.clone()]);
        assert_eq!(keys, [(2, 1), (1, 0)]);
        assert_eq!(files[0].name, "Б.wav");
        assert_eq!(files[0].text, "Правка");
        assert_eq!(files[1].text, "");
        a.results[0].edited = Some("Написано после начала записи".into());
        b.chosen = 0;
        let mut history = [b, a];
        mark_saved(&mut history, keys, files);
        assert_eq!(history[0].results[1].saved.as_deref(), Some("Правка"));
        assert!(history[0].results[0].saved.is_none());
        assert!(history[1].results[0].dirty());
    }
}
