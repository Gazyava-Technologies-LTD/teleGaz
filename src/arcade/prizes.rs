//! Призы меняют копию текста только по отдельному нажатию. Лишних копий
//! расшифровки в состоянии игры нет. Микрофон и буфер обмена не читаются.
use crate::i18n::tr_format;
pub const SPEAKING_TIME: usize = 2;
const LIST: [(&str, &str); 8] = [
    ("Радио «Наоборот»", "Развернуть слова в каждой строке"),
    ("Режиссёр пауз", "Разбить текст на короткие реплики"),
    ("Минута славы", "Оценить длительность выступления"),
    ("Главные герои", "Найти самые частые слова"),
    ("Антиэхо", "Убрать подряд идущие повторы"),
    ("Караоке", "Разложить текст по четыре слова"),
    ("Дырявый диктант", "Спрятать каждое пятое слово"),
    ("Монтажёр", "Пронумеровать предложения"),
];
const LIST_EN: [(&str, &str); 8] = [
    ("Reverse Radio", "Reverse word order on each line"),
    ("Pause Director", "Split text into short lines"),
    ("Minute of Fame", "Estimate speaking time"),
    ("Main Characters", "Find the most frequent words"),
    ("Echo Filter", "Remove consecutive repeats"),
    ("Karaoke", "Break text into four-word lines"),
    ("Missing Words", "Hide every fifth word"),
    ("Film Editor", "Number the sentences"),
];
pub fn list() -> &'static [(&'static str, &'static str)] {
    if crate::i18n::english() {
        &LIST_EN
    } else {
        &LIST
    }
}

pub fn apply(i: usize, text: &str) -> String {
    let words: Vec<_> = text.split_whitespace().collect();
    let lines = || {
        text.split_inclusive(['.', '!', '?', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    match i {
        0 => text
            .lines()
            .map(|line| line.split_whitespace().rev().collect::<Vec<_>>().join(" "))
            .collect::<Vec<_>>()
            .join("\n"),
        1 => lines()
            .flat_map(|line| line.split_inclusive([',', '—', ';']))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        SPEAKING_TIME => [95, 130, 165]
            .iter()
            .map(|rate| {
                let sec = (words.len() * 60).div_ceil(*rate);
                tr_format!(
                    "{rate} слов/мин    {:02}:{:02}",
                    "{rate} wpm    {:02}:{:02}",
                    sec / 60,
                    sec % 60
                )
            })
            .collect::<Vec<_>>()
            .join("\n"),
        3 => {
            let mut freq = std::collections::BTreeMap::new();
            for w in text
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| w.chars().count() > 2)
            {
                *freq.entry(w.to_lowercase()).or_insert(0usize) += 1;
            }
            let mut v = freq.into_iter().collect::<Vec<_>>();
            v.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
            v.iter()
                .take(12)
                .map(|(w, n)| format!("{n} ×  {w}"))
                .collect::<Vec<_>>()
                .join("\n")
        }
        4 => {
            let mut v = words;
            v.dedup_by(|a, b| a.to_lowercase() == b.to_lowercase());
            v.join(" ")
        }
        5 => words
            .chunks(4)
            .map(|v| v.join(" "))
            .collect::<Vec<_>>()
            .join("\n"),
        6 => words
            .iter()
            .enumerate()
            .map(|(n, &s)| if n % 5 == 4 { "______" } else { s })
            .collect::<Vec<_>>()
            .join(" "),
        7 => lines()
            .enumerate()
            .map(|(n, line)| format!("{:02}  {line}", n + 1))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_effects_are_local_and_distinct() {
        let s = "Один, два три четыре пять. Привет привет мир!";
        let set = (0..LIST.len())
            .map(|i| apply(i, s))
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(set.len(), 8);
        assert!(apply(6, s).contains("______"));
        assert!(apply(3, s).contains("2 ×  привет"));
        assert!(apply(4, s).contains("Привет мир!"));
    }
}
