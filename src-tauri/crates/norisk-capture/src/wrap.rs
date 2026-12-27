#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub start: usize,
    pub seen: usize,
}

pub fn rows(letters: &[(char, f32)], width: f32) -> Vec<Row> {
    let hung = |start: usize, end: usize| {
        let spaces = letters[start..end].iter().rev().take_while(|(letter, _)| *letter == ' ');
        Row { start, seen: end - spaces.count() }
    };

    let mut rows = Vec::new();
    let (mut start, mut pen, mut gap) = (0, 0.0f32, None);
    for (at, &(letter, advance)) in letters.iter().enumerate() {
        if letter == '\n' {
            rows.push(if pen > width { hung(start, at) } else { Row { start, seen: at } });
            (start, pen, gap) = (at + 1, 0.0, None);
            continue;
        }
        if letter == ' ' {
            pen += advance;
            gap = Some(at + 1);
            continue;
        }
        if pen > 0.0 && pen + advance > width {
            if let Some(word) = gap.take() {
                rows.push(hung(start, word));
                start = word;
                pen = letters[word..at].iter().fold(0.0, |sum, (_, advance)| sum + advance);
            }
            if pen > 0.0 && pen + advance > width {
                rows.push(Row { start, seen: at });
                (start, pen) = (at, 0.0);
            }
        }
        pen += advance;
    }
    let end = letters.len();
    rows.push(if pen > width { hung(start, end) } else { Row { start, seen: end } });
    rows
}
