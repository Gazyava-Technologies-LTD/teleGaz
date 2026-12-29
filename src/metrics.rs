//! Сравнение двух расшифровок на одних и тех же записях.
//!
//! WER и CER выражены в процентах. Ошибки и длины эталонов сначала
//! суммируются по корпусу, чтобы короткие фразы не получили лишнего веса.
//! Из-за вставок результат иногда превышает 100 %. Интервал для разности
//! WER оценивается парным бутстрэпом по записям, без группировки по диктору.

use serde_json::{Value, json};

/// Регистр и различие е/ё игнорируем. Знаки препинания, включая дефисы,
/// разделяют слова. Цифры не переводим в слова. Убираем знак ударения.
fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = false;
    for ch in s.chars().flat_map(char::to_lowercase) {
        match ch {
            '\u{0301}' | '\u{0308}' | '\u{0300}' => continue,
            '\u{0306}' if !space && out.ends_with('и') => {
                out.pop();
                out.push('й');
            }
            c if c.is_alphanumeric() => {
                if space && !out.is_empty() {
                    out.push(' ');
                }
                space = false;
                out.push(if c == 'ё' { 'е' } else { c });
            }
            _ => space = true,
        }
    }
    out
}

#[derive(Clone, Copy, Default)]
struct Edits {
    sub: usize,
    del: usize,
    ins: usize,
}

impl Edits {
    fn count(self) -> usize {
        self.sub + self.del + self.ins
    }
}

/// Редакционное расстояние Левенштейна. Храним одну строку матрицы.
/// При равной стоимости предпочитаем диагональ, затем удаление, затем вставку.
fn distance<T: Eq>(reference: &[T], hypothesis: &[T]) -> Edits {
    let mut row: Vec<Edits> = (0..=hypothesis.len())
        .map(|ins| Edits {
            ins,
            ..Edits::default()
        })
        .collect();
    for (i, a) in reference.iter().enumerate() {
        let mut diag = row[0];
        row[0].del = i + 1;
        for (j, b) in hypothesis.iter().enumerate() {
            let top = row[j + 1];
            let left = row[j];
            let mut best = diag;
            if a != b {
                best.sub += 1;
                if top.count() + 1 < best.count() {
                    best = Edits {
                        del: top.del + 1,
                        ..top
                    };
                }
                if left.count() + 1 < best.count() {
                    best = Edits {
                        ins: left.ins + 1,
                        ..left
                    };
                }
            }
            row[j + 1] = best;
            diag = top;
        }
    }
    row[hypothesis.len()]
}

/// Для пустого эталона и пустой гипотезы возвращаем ноль. Если весь
/// эталон пуст, каждую вставку считаем одной ошибкой на условную единицу.
fn pct(errors: usize, units: usize) -> f64 {
    100.0 * errors as f64 / units.max(1) as f64
}

#[derive(Default)]
struct Stats {
    words: usize,
    chars: usize,
    ops: Edits,
    char_errors: usize,
    exact: usize,
}

impl Stats {
    fn add(&mut self, reference: &str, hypothesis: &str) -> (usize, usize) {
        let r = reference.split_whitespace().collect::<Vec<_>>();
        let h = hypothesis.split_whitespace().collect::<Vec<_>>();
        let ops = distance(&r, &h);
        self.words += r.len();
        self.ops.sub += ops.sub;
        self.ops.del += ops.del;
        self.ops.ins += ops.ins;
        self.exact += usize::from(ops.count() == 0);
        // CER измеряем по символам Unicode, исключая пробелы.
        let letters = |s: &str| s.chars().filter(|&x| x != ' ').collect::<Vec<_>>();
        let chars = letters(reference);
        self.chars += chars.len();
        self.char_errors += distance(&chars, &letters(hypothesis)).count();
        (r.len(), ops.count())
    }

    fn summary(&self) -> Value {
        json!({
            "wer": pct(self.ops.count(), self.words),
            "cer": pct(self.char_errors, self.chars),
            "sub": self.ops.sub, "del": self.ops.del, "ins": self.ops.ins,
            "exact": self.exact
        })
    }
}

/// Оценка одной пары строк. Поле edits содержит суммарное число словесных
/// ошибок, words и chars — длины нормализованного эталона.
pub fn score(reference: &str, hypothesis: &str) -> Value {
    let mut a = Stats::default();
    a.add(&normalize(reference), &normalize(hypothesis));
    json!({
        "wer": pct(a.ops.count(), a.words), "cer": pct(a.char_errors, a.chars),
        "sub": a.ops.sub, "del": a.ops.del, "ins": a.ops.ins, "edits": a.ops.count(),
        "words": a.words, "chars": a.chars
    })
}

/// Парный бутстрэп. Каждая запись хранит число эталонных слов и разницу
/// в числе ошибок. В каждом повторе те же индексы с возвращением используются
/// одновременно для обеих моделей. Знаменатель каждый раз считаем заново.
fn interval(pairs: &[(usize, i64)]) -> (f64, f64) {
    if pairs.is_empty() {
        return (0.0, 0.0);
    }
    const REPEATS: usize = 10_000;
    let mut draws = Vec::with_capacity(REPEATS);
    // Воспроизводимая последовательность SplitMix64 с фиксированным началом.
    let mut state = 0x5449_4e59_4153_5201_u64;
    for _ in 0..REPEATS {
        let mut words = 0;
        let mut diff = 0_i64;
        for _ in pairs {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^= z >> 31;
            let index = ((u128::from(z) * pairs.len() as u128) >> 64) as usize;
            words += pairs[index].0;
            diff += pairs[index].1;
        }
        draws.push(100.0 * diff as f64 / words.max(1) as f64);
    }
    draws.sort_unstable_by(f64::total_cmp);
    let quantile = |q: f64| {
        let index = q * (REPEATS - 1) as f64;
        let low = draws[index.floor() as usize];
        low + index.fract() * (draws[index.ceil() as usize] - low)
    };
    (quantile(0.025), quantile(0.975))
}

/// На входе тройки из эталона и распознаваний INT4 и FP32 в таком порядке.
/// delta, low, high — разность WER в процентных пунктах и границы 95% ДИ.
/// Отрицательная разность означает преимущество FP32. Победы считаем по
/// числу словесных ошибок в каждой записи. exact — число полных совпадений.
/// В группу no_numbers попадают записи без цифр в исходном эталоне.
pub fn compare(rows: &[(String, String, String)]) -> Value {
    let (mut a, mut b) = (Stats::default(), Stats::default());
    let mut pairs = Vec::with_capacity(rows.len());
    let (mut wins_a, mut wins_b) = (0usize, 0usize);
    let (mut n, mut words, mut err_a, mut err_b) = (0usize, 0usize, 0usize, 0usize);
    for (raw, int4, fp32) in rows {
        let reference = normalize(raw);
        let (w, ea) = a.add(&reference, &normalize(int4));
        let (_, eb) = b.add(&reference, &normalize(fp32));
        pairs.push((w, eb as i64 - ea as i64));
        wins_a += usize::from(ea < eb);
        wins_b += usize::from(eb < ea);
        if !raw.chars().any(char::is_numeric) {
            n += 1;
            words += w;
            err_a += ea;
            err_b += eb;
        }
    }
    let (low, high) = interval(&pairs);
    let delta = 100.0 * (b.ops.count() as f64 - a.ops.count() as f64) / a.words.max(1) as f64;
    json!({
        "n": rows.len(), "words": a.words, "chars": a.chars,
        "int4": a.summary(), "fp32": b.summary(), "delta": delta,
        "low": low, "high": high, "wins_int4": wins_a, "wins_fp32": wins_b,
        "ties": rows.len() - wins_a - wins_b,
        "no_numbers": {
            "n": n, "int4_wer": pct(err_a, words), "fp32_wer": pct(err_b, words)
        }
    })
}
