//! Очередь состоит из вкладок. Порядок задаётся при добавлении файлов,
//! завершение задания меняет только состояние вкладки с тем же id.
//! В работе один Job. Параллельность A/B уже реализована внутри worker.
use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum TabState {
    Queued,
    Running,
    Ready,
    Failed(String),
}

pub(super) struct AudioTab {
    pub(super) id: usize,
    pub(super) name: String,
    pub(super) path: Option<PathBuf>,
    pub(super) state: TabState,
}

impl AudioTab {
    /// У диктовки нет пути на диске. Меняем только её служебный заголовок
    /// при смене языка, даже если у настоящего файла такое же имя.
    pub(super) fn display_name(&self) -> &str {
        if self.path.is_none() {
            tr("Запись с микрофона", "Microphone recording")
        } else {
            &self.name
        }
    }

    fn file(id: usize, path: PathBuf) -> Self {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        Self {
            id,
            name,
            path: Some(path),
            state: TabState::Queued,
        }
    }
}

/// Индекс в Vec может поменяться после закрытия любой соседней вкладки.
/// Для выбора и для фоновых задач наружу всегда возвращаем устойчивый id.
fn neighbor(files: &[AudioTab], active: Option<usize>, backwards: bool) -> Option<usize> {
    let count = files.len();
    if count == 0 {
        return None;
    }
    let i = files.iter().position(|f| Some(f.id) == active);
    let next = match (i, backwards) {
        (None, false) => 0,
        (None, true) => count - 1,
        (Some(i), true) => (i + count - 1) % count,
        (Some(i), false) => (i + 1) % count,
    };
    Some(files[next].id)
}

fn next_waiting(files: &[AudioTab], paused: bool, busy: bool) -> Option<usize> {
    if paused || busy {
        return None;
    }
    files.iter().position(|f| f.state == TabState::Queued)
}

/// Объём PCM предсказуем: 16 000 четырёхбайтовых отсчётов в секунду.
/// В кэше фоновых файлов оставляем до 30 минут. Тексты, субтитры, пики и
/// оригинальные записи микрофона не зависят от размера этого кэша.
fn trim_audio(history: &mut [Entry], active: Option<usize>, mut budget: usize) {
    for entry in history.iter_mut().rev() {
        let clip = &mut entry.clip;
        if active == Some(entry.id) || clip.recording.is_some() {
            continue;
        }
        if clip.samples.len() > budget {
            clip.samples = Arc::new(Vec::new());
        } else {
            budget -= clip.samples.len();
        }
    }
}

impl Studio {
    /// Клавиатура и кнопки используют одну проверку доступности. Чтение,
    /// правка и сохранение других вкладок не зависят от скорости движка.
    pub(super) fn allowed(&self, command: Cmd) -> bool {
        use Cmd::*;
        match command {
            Settings | About | Updates | Soda | Close | ConfirmClose | Min | Max | Panel
            | Palette | Themes | ApplyTheme(_) => true,
            Cancel => self.progress.is_some(),
            CancelExport => self.pending_export.is_some() && !self.exporting,
            Mic => self.progress.is_none(),
            _ if self.recorder.is_some() => false,
            Copy | Save | Srt => self.rec().is_some() && self.active_id != self.running_id,
            Play | Wav | Seek(_) | Result(_) => self.active().is_some(),
            SelectTab(_) | CloseTab(_) | Open | Page(_) | Game(_) => true,
            NextTab(_) => !self.files.is_empty(),
            BatchFolder | BatchZip => {
                !self.exporting
                    && self.pending_export.is_none()
                    && self
                        .files
                        .iter()
                        .any(|f| !matches!(f.state, TabState::Failed(_)))
            }
            PauseQueue => {
                self.transfer.is_none()
                    && (self.paused || self.files.iter().any(|f| f.state == TabState::Queued))
            }
            RetryTab(_) => self.transfer.is_none(),
            Clear | ConfirmClear => !self.busy() && !self.exporting,
            _ => !self.busy(),
        }
    }

    pub(super) fn execution_title(&self) -> String {
        let Some(id) = self.running_id else {
            return self.progress_title();
        };
        self.files
            .iter()
            .find(|f| f.id == id)
            .map(|f| f.display_name().to_owned())
            .unwrap_or_else(|| tr("Остановка…", "Stopping…").into())
    }

    pub(super) fn tab_dirty(&self, id: usize, cx: &App) -> bool {
        let Some(entry) = self.history.iter().find(|e| e.id == id) else {
            return false;
        };
        entry.clip.unsaved_audio()
            || entry.results.iter().enumerate().any(|(i, r)| {
                if self.active_id == Some(id) && self.result == i {
                    self.editor.read(cx).text() != r.saved.as_deref().unwrap_or(&r.text.text)
                } else {
                    r.dirty()
                }
            })
    }

    // Не вызываем set_text при возврате на вкладку. У её редактора уже есть
    // каретка, выделение и собственные стеки отмены и повтора.
    pub(super) fn bind_editor(&mut self, id: usize, cx: &mut Context<Self>) {
        self.active_id = Some(id);
        self.selected = self
            .history
            .iter()
            .position(|e| e.id == id)
            .unwrap_or(usize::MAX);
        let Some(entry) = self.active() else {
            self.result = 0;
            self.editor = cx.new(Editor::new);
            return;
        };
        let chosen = entry.chosen;
        let key = (id, chosen);
        if let Some(editor) = self.editors.get(&key) {
            self.editor = editor.clone();
        } else {
            let text = entry.results[chosen].display().to_owned();
            let editor = cx.new(Editor::new);
            editor.update(cx, |v, cx| v.set_text(text, cx));
            cx.observe(&editor, |_, _, cx| cx.notify()).detach();
            self.editors.insert(key, editor.clone());
            self.editor = editor;
        }
        self.result = chosen;
    }

    pub(super) fn select_tab(&mut self, id: usize, cx: &mut Context<Self>) {
        if !self.files.iter().any(|f| f.id == id) {
            return;
        }
        self.remember(cx);
        self.stop_sound();
        self.preview = None;
        self.narrow_panel = false;
        self.menu = false;
        self.page = Page::Text;
        self.bind_editor(id, cx);
        trim_audio(&mut self.history, self.active_id, 28_800_000);
        cx.notify();
    }

    pub(super) fn cycle_tab(&mut self, backwards: bool, cx: &mut Context<Self>) {
        if let Some(id) = neighbor(&self.files, self.active_id, backwards) {
            self.select_tab(id, cx)
        }
    }

    pub(super) fn open_files(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        if self.recorder.is_some() {
            self.status = tr(
                "Сначала остановите запись микрофона",
                "Stop the microphone recording first",
            )
            .into();
            cx.notify();
            return;
        }
        // В очередь кладём только пути. Даже пакет из сотен файлов не
        // создаёт сотни декодеров. Новые файлы встают в конец списка.
        let first = self.files.len();
        let follow = self.active_id.is_none() || (self.running_id.is_none() && !self.paused);
        for path in paths {
            self.next_id += 1;
            self.files.push(AudioTab::file(self.next_id, path));
        }
        if follow && self.transfer.is_none() {
            self.select_tab(self.files[first].id, cx);
        } else if self.active_id.is_none() {
            self.bind_editor(self.files[first].id, cx);
        }
        self.status = tr_format!(
            "Добавлено файлов: {}",
            "Files added: {}",
            self.files.len() - first
        );
        self.advance(cx);
        cx.notify();
    }

    pub(super) fn add_recording(&mut self, clip: Clip, cx: &mut Context<Self>) {
        self.remember(cx);
        self.next_id += 1;
        let id = self.next_id;
        self.files.push(AudioTab {
            id,
            name: clip.name.clone(),
            state: TabState::Queued,
            path: None,
        });
        // До запуска устанавливаем активной ещё пустую вкладку. Звук
        // микрофона остаётся доступен, даже если модель не откроется.
        self.history.push(Entry::recording(id, clip, self.language));
        self.select_tab(id, cx);
        self.advance(cx);
    }

    /// Повторное распознавание не уничтожает отредактированный результат.
    /// При наличии правок создаём ещё одну вкладку с тем же источником.
    pub(super) fn run_active(&mut self, cx: &mut Context<Self>) {
        if self.page == Page::Models && self.files.iter().any(|f| f.state == TabState::Queued) {
            self.paused = false;
            if let Some(id) = self
                .files
                .iter()
                .find(|f| f.state == TabState::Queued)
                .map(|f| f.id)
            {
                self.select_tab(id, cx);
            }
            self.advance(cx);
            return;
        }
        let Some(id) = self.active_id else {
            self.choose(cx);
            return;
        };
        self.remember(cx);
        let Some(idx) = self.files.iter().position(|f| f.id == id) else {
            return;
        };
        if self
            .active()
            .is_some_and(|e| e.results.iter().any(|r| r.edited.is_some() || r.dirty()))
        {
            if let Some(path) = self.files[idx].path.clone() {
                self.open_files(vec![path], cx);
            } else if let Some(e) = self.active() {
                self.add_recording(e.clip.clone(), cx);
            }
            return;
        }
        self.files[idx].state = TabState::Queued;
        self.paused = false;
        self.advance(cx);
    }

    pub(super) fn retry_tab(&mut self, id: usize, cx: &mut Context<Self>) {
        if let Some(file) = self
            .files
            .iter_mut()
            .find(|f| f.id == id && matches!(f.state, TabState::Failed(_)))
        {
            file.state = TabState::Queued;
            self.advance(cx);
        }
    }

    pub(super) fn advance(&mut self, cx: &mut Context<Self>) {
        let Some(index) = next_waiting(&self.files, self.paused, self.busy()) else {
            if !self.busy() && !self.files.iter().any(|f| f.state == TabState::Queued) {
                self.paused = false;
            }
            self.check_export(cx);
            return;
        };
        if !self.model_ready(self.mode, cx) {
            return;
        }
        let file = &mut self.files[index];
        let id = file.id;
        let input = if let Some(path) = &file.path {
            Input::File(path.clone())
        } else if let Some(e) = self.history.iter().find(|e| e.id == id) {
            Input::Ready(e.clip.clone())
        } else {
            file.state = TabState::Failed(tr("Звук недоступен", "Audio unavailable").into());
            self.advance(cx);
            return;
        };
        file.state = TabState::Running;
        self.running_id = Some(id);
        self.started = Instant::now();
        self.status = tr_format!(
            "Распознавание / {}",
            "Transcribing / {}",
            file.display_name()
        );
        let progress = Arc::new(AtomicUsize::new(0));
        self.progress = Some(progress.clone());
        let job = Job {
            id,
            input,
            mode: self.mode,
            lang: self.language,
            beam: self.beam,
            threads: self.threads,
            status: progress.clone(),
        };
        let mut cache = std::mem::take(&mut self.cache);
        self.ticker(cx);
        let task = cx.background_spawn(async move {
            let outcome = job.run(&mut cache);
            (outcome, cache)
        });
        cx.spawn(async move |view, cx| {
            let (done, cache) = task.await;
            let _ = view.update(cx, |s, cx| {
                s.cache = cache;
                s.progress = None;
                s.running_id = None;
                let result = if progress.load(Ordering::Relaxed) == CANCEL {
                    Err(tr("Остановлено", "Stopped").to_owned())
                } else {
                    done
                };
                s.finish_file(id, result, cx);
                // Ошибка одного входа не блокирует остальные. Ещё одно
                // задание запускается только после возврата общего кэша.
                s.check_export(cx);
                s.advance(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn finish_file(&mut self, id: usize, done: Result<Entry, String>, cx: &mut Context<Self>) {
        let Some(tab) = self.files.iter_mut().find(|f| f.id == id) else {
            return;
        };
        let name = tab.display_name().to_owned();
        match done {
            Ok(entry) => {
                tab.state = TabState::Ready;
                let empty = entry.results[entry.chosen].text.text.trim().is_empty();
                if let Some(old) = self.history.iter_mut().find(|e| e.id == id) {
                    *old = entry;
                } else {
                    self.history.push(entry);
                }
                self.editors.retain(|(file, _), _| *file != id);
                // Завершение фонового задания не забирает фокус у того,
                // кто правит текст, смотрит журнал или играет.
                if self.active_id == Some(id) {
                    self.bind_editor(id, cx);
                }
                self.status = if empty {
                    tr_format!("{name} / Речь не найдена", "{name} / No speech detected")
                } else {
                    tr_format!("{name} / Готово", "{name} / Done")
                };
                trim_audio(&mut self.history, self.active_id, 28_800_000);
            }
            Err(error) => {
                tab.state = if self
                    .history
                    .iter()
                    .any(|e| e.id == id && e.results.first().is_some_and(|r| !r.is_recording()))
                {
                    TabState::Ready
                } else {
                    TabState::Failed(error.clone())
                };
                self.status = format!("{name} / {error}");
            }
        }
        if self.files.iter().any(|f| f.id == id && f.path.is_none())
            && let Some(message) = self.mic_notice.take()
        {
            self.status = tr_format!(
                "{message} Сохраните WAV из вкладки.",
                "{message} Save the WAV file from this tab."
            );
        }
    }

    pub(super) fn close_tab(&mut self, id: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.remember(cx);
        if self.tab_dirty(id, cx) || self.running_id == Some(id) || self.pending_export.is_some() {
            let Some(tab) = self.files.iter().find(|f| f.id == id) else {
                return;
            };
            let message = tr_format!(
                "{}\nВкладка будет исключена из очереди и отложенного экспорта. Несохранённые правки и звук микрофона будут потеряны.",
                "{}\nThis tab will be removed from the queue and the scheduled export. You’ll lose unsaved edits and microphone audio.",
                tab.display_name(),
            );
            let prompt = w.prompt(
                PromptLevel::Warning,
                tr("Закрыть вкладку?", "Close tab?"),
                Some(&message),
                &[tr("Отмена", "Cancel"), tr("Закрыть", "Close")],
                cx,
            );
            cx.spawn(async move |view, cx| {
                if matches!(prompt.await, Ok(1)) {
                    let _ = view.update(cx, |s, cx| s.remove_tab(id, cx));
                }
            })
            .detach();
        } else {
            self.remove_tab(id, cx);
        }
    }

    fn remove_tab(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some(pos) = self.files.iter().position(|f| f.id == id) else {
            return;
        };
        self.remember(cx);
        if self.running_id == Some(id)
            && let Some(t) = &self.progress
        {
            t.store(CANCEL, Ordering::Relaxed);
        }
        self.files.remove(pos);
        self.history.retain(|e| e.id != id);
        self.editors.retain(|(file, _), _| *file != id);
        let previous = self.active_id;
        self.selected = usize::MAX;
        if previous == Some(id) {
            self.stop_sound();
            self.active_id = None;
            self.editor = cx.new(Editor::new);
            if !self.files.is_empty() {
                let next = pos.min(self.files.len() - 1);
                self.bind_editor(self.files[next].id, cx);
            }
        } else if let Some(active) = previous {
            self.selected = self
                .history
                .iter()
                .position(|e| e.id == active)
                .unwrap_or(usize::MAX);
        }
        self.check_export(cx);
        if !self.files.iter().any(|f| f.state == TabState::Queued) {
            self.paused = false;
        }
        cx.notify();
    }

    pub(super) fn forget_waiting(&mut self, cx: &mut Context<Self>) {
        let queued: Vec<_> = self
            .files
            .iter()
            .filter(|f| {
                f.state == TabState::Queued
                    && f.path.is_some()
                    && !self.history.iter().any(|e| e.id == f.id)
            })
            .map(|f| f.id)
            .collect();
        for id in queued {
            self.remove_tab(id, cx);
        }
    }

    pub(super) fn play_active(&mut self, from: f32, cx: &mut Context<Self>) {
        let Some(entry) = self.active() else {
            return;
        };
        if !entry.clip.samples.is_empty() {
            self.play(entry.clip.samples.clone(), from, cx);
            return;
        }
        let id = entry.id;
        let Some(path) = self
            .files
            .iter()
            .find(|f| f.id == id)
            .and_then(|f| f.path.clone())
        else {
            return;
        };
        self.stop_sound();
        let request = self.sound_request;
        self.status = tr(
            "Читаю аудио для воспроизведения…",
            "Loading audio for playback…",
        )
        .into();
        let task = cx.background_spawn(async move { crate::audio::load(&path, || true) });
        cx.spawn(async move |view, cx| {
            let pcm = task.await;
            let _ = view.update(cx, |s, cx| {
                if s.active_id != Some(id) || s.sound_request != request {
                    return;
                }
                match pcm {
                    Ok(samples) => {
                        let audio = Arc::new(samples);
                        if let Some(e) = s.history.get_mut(s.selected) {
                            e.clip.samples = audio.clone();
                        }
                        s.play(audio, from, cx);
                        s.status = tr("Воспроизведение", "Playing").into();
                    }
                    Err(e) => s.status = e,
                }
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{Arc, AudioTab, Clip, Entry, TabState, neighbor, next_waiting, trim_audio};
    #[test]
    fn tab_switches_wrap_and_closed_ids_are_never_indices() {
        let mut list: Vec<_> = (1..=25)
            .map(|n| AudioTab::file(n * 2, format!("{n}.wav").into()))
            .collect();
        list.remove(2);
        assert_eq!(neighbor(&list, Some(4), false), Some(8));
        assert_eq!(neighbor(&list, Some(2), true), Some(50));
        assert_eq!(neighbor(&list, Some(50), false), Some(2));
        assert_eq!(neighbor(&[], None, true), None);
    }
    #[test]
    fn failed_tab_does_not_stop_fifo_and_pause_prevents_a_new_job() {
        let mut tabs: Vec<_> = (0..20)
            .map(|n| AudioTab::file(n, format!("{n}.wav").into()))
            .collect();
        tabs[0].state = TabState::Ready;
        tabs[1].state = TabState::Failed("Плохой файл".into());
        assert_eq!(next_waiting(&tabs, false, false), Some(2));
        assert_eq!(next_waiting(&tabs, true, false), None);
        assert_eq!(next_waiting(&tabs, false, true), None);
    }
    #[test]
    fn releasing_pcm_keeps_duration_peaks_and_microphone() {
        let mut entries: Vec<_> = (0..4)
            .map(|i| Entry::recording(i, Clip::new("x".into(), vec![0.25; 16000]), "ru"))
            .collect();
        entries[0].clip.recording = Some(Arc::new(false.into()));
        trim_audio(&mut entries, Some(2), 16000);
        assert!(entries[1].clip.samples.is_empty());
        assert_eq!(entries[1].clip.duration(), 1.);
        assert!(!entries[1].clip.peaks.is_empty());
        for i in [0, 2, 3] {
            assert_eq!(entries[i].clip.samples.len(), 16000);
        }
    }
}
