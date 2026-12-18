//! Convert math only. Never treat OCR or a document-supplied string as Typst source.
use super::world::{Files, font, text};
use anyhow::{Result, bail, ensure};
use regex::{Captures, Regex};
use std::sync::LazyLock;

// MiTeX 0.2.4 uses its bundled aliases when emitting Typst even with a custom
// parser spec. Translate whole TeX control words before parsing. Consume "\\" as
// a unit so the start of the next matrix row isn't mistaken for a command.
static COMMAND: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\\\|\\[a-zA-Z]+").unwrap());
fn compatible_command(command: &str, braced: bool) -> &str {
    match &command[1..] {
        // OCR often uses declarations like \rm{BAC} as single-argument
        // commands. MiTeX otherwise consumes the rest of the expression as
        // extra arguments. Keep genuine declarations such as {\rm AB} intact.
        "rm" if braced => r"\mathrm",
        "bf" if braced => r"\mathbf",
        "it" if braced => r"\mathit",
        "cal" if braced => r"\mathcal",
        "tt" if braced => r"\mathtt",
        "sf" if braced => r"\mathsf",
        "frak" if braced => r"\mathfrak",
        "partial" => "∂",
        "cap" => "∩",
        "bigcap" => "⋂",
        "sqcap" => "⊓",
        "doublecap" | "Cap" => "⋒",
        "bigplus" | "bigoplus" => "⨁",
        "bigdot" | "bigodot" => "⨀",
        "bigtimes" | "bigotimes" => "⨂",
        "oplus" => "⊕",
        "otimes" => "⊗",
        "odot" => "⊙",
        "ominus" => "⊖",
        "circleddash" => "⊝",
        "circledast" => "⊛",
        "circledcirc" => "⊚",
        "langle" | "lang" => "⟨",
        "rangle" | "rang" => "⟩",
        "llbracket" => "⟦",
        "rrbracket" => "⟧",
        "hbar" | "hslash" => "ℏ",
        "dashleftarrow" => "⇠",
        "dashrightarrow" => "⇢",
        "mho" => "℧",
        "varGamma" => "𝛤",
        "varDelta" => "𝛥",
        "varTheta" => "𝛩",
        "varLambda" => "𝛬",
        "varXi" => "𝛯",
        "varPi" => "𝛱",
        "varSigma" => "𝛴",
        "varUpsilon" => "𝛶",
        "varPhi" => "𝛷",
        "varPsi" => "𝛹",
        "varOmega" => "𝛺",
        "rarr" => "→",
        "larr" => "←",
        "enskip" => r"\enspace",
        "bm" => r"\boldsymbol",
        "mathscr" => r"\mathcal",
        "wideparen" | "arc" | "overparen" => r"\overgroup",
        "underparen" => r"\undergroup",
        "underbar" => r"\underline",
        "set" => r"\Set",
        "Bra" => r"\bra",
        "Ket" => r"\ket",
        "Braket" => r"\braket",
        "allowbreak" => " ",
        _ => command,
    }
}

static ROOT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"mitexsqrt\(\\\[([^\]]*?)\\\],").unwrap());
// TeX allows a single delimiter in \big, \middle or \left ... \right.
// As with MiTeX's escaped parentheses, keep these as glyphs, not Typst groups.
static FENCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[⟨⟩⟦⟧⌊⌋⌈⌉]").unwrap());
static TEXT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"#text(math|normal|bf|it|md|rm|sf|tt|up)\[((?:\\.|[^\\\[\]])*)\];").unwrap()
});
static ESCAPED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\([[:punct:]⟨⟩⟦⟧⌊⌋⌈⌉])").unwrap());
static CIRCLED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\\textcircled\s*\{\s*([1-4][0-9]|50|.)\s*\}").unwrap());
fn circled(label: &str) -> Option<char> {
    let ch = label.chars().next()?;
    let code = match ch {
        'A'..='Z' => 'Ⓐ' as u32 + ch as u32 - 'A' as u32,
        'a'..='z' => 'ⓐ' as u32 + ch as u32 - 'a' as u32,
        '0'..='9' => match label.parse::<u32>().ok()? {
            0 => '⓪' as u32,
            n @ 1..=20 => '①' as u32 + n - 1,
            n @ 21..=35 => '㉑' as u32 + n - 21,
            n => '㊱' as u32 + n - 36,
        },
        _ => {
            '㉠' as u32
                + "ㄱㄴㄷㄹㅁㅂㅅㅇㅈㅊㅋㅌㅍㅎ가나다라마바사아자차카타파하".chars().position(|c| c == ch)?
                    as u32
        }
    };
    char::from_u32(code)
}
static ARROW_LABEL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\\x[a-zA-Z]+)\s*\[([^\[\]]*)\]").unwrap());
// Accept only literal dimensions and names, never executable Typst arguments.
static DIMENSION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(hspace|vspace|raisebox)\(([0-9. +\-]+)([a-z ]+)([,)])").unwrap());
static COLOR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(colortext|colorbox)\(([a-zA-Z ]+),").unwrap());
static JOINED_MID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\mid([a-zA-Z])\b").unwrap());
static SPACING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\\\\\s*\[[0-9.]+(?:pt|em|ex|mm|cm)\]").unwrap());
static ENV: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\\(begin|end)\s*\{(d?cases|aligned|gathered|align\*?)\}").unwrap());
static BAD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\\(?:[egx]?def|let|catcode|input|write|include|usepackage|RequirePackage|documentclass|label|tag|newcommand|renewcommand|providecommand|newenvironment|renewenvironment|href|url|html|class|style|color|link)\b").unwrap()
});

/// Inline editor and equation dialog use the same preview layout.
pub fn preview(tex: &str) -> Result<typst_layout::PagedDocument> {
    let m = convert(tex)?;
    Files::default().compile(format!(
        "#set page(width:auto, height:auto, margin: 1.6pt, fill:none)\n#set text(font: (\"New Computer Modern Math\", \"{}\"), fill:white, size: 15pt)\n$ {m} $",
        font("serif")
    ))
}

/// The printed page also uses display style for formulas within a sentence.
pub fn display(tex: &str) -> Result<String> {
    Ok(format!("$display({})$", convert(tex)?))
}

pub fn convert(tex: &str) -> Result<String> {
    let mut nest = 0;
    ensure!(
        !tex.trim().is_empty() && tex.len() <= 16_384 && !BAD.is_match(tex),
        "수식 길이 또는 명령을 확인하세요."
    );
    let mut escaped = false;
    for c in tex.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        match c {
            '\\' => escaped = true,
            '{' => {
                nest += 1;
                ensure!(nest <= 64, "수식 괄호가 너무 깊습니다.");
            }
            '}' => {
                nest -= 1;
                ensure!(nest >= 0, "수식 괄호가 맞지 않습니다.");
            }
            '#' | '$' => bail!("수식 안에 잘못된 구분 기호가 있습니다."),
            _ => {}
        }
    }
    ensure!(nest == 0, "닫지 않은 수식 괄호가 있습니다.");
    let tx = CIRCLED.replace_all(tex, |c: &Captures<'_>| {
        circled(&c[1]).map_or_else(|| c[0].to_owned(), |ch| ch.to_string())
    });
    let tx = ARROW_LABEL.replace_all(&tx, r"\underset{$2}$1");
    let tx = SPACING.replace_all(&tx, r"\\");
    let tx = ENV.replace_all(&tx, |c: &Captures<'_>| {
        if c[2].ends_with("cases") { format!(r"\{}{{cases}}", &c[1]) } else { String::new() }
    });
    let tx = JOINED_MID.replace_all(&tx, r"\mid $1");
    let normalized = COMMAND.replace_all(&tx, |c: &Captures<'_>| {
        let command = c.get(0).unwrap();
        let braced = tx[command.end()..].trim_start().starts_with('{');
        compatible_command(command.as_str(), braced).to_owned()
    });
    let result = std::panic::catch_unwind(|| mitex::convert_math_no_macro(normalized.trim(), None))
        .map_err(|_| anyhow::anyhow!("수식 변환 오류"))?
        .map_err(|e| anyhow::anyhow!("수식 변환 오류 · {e}"))?;
    let out = ROOT
        .replace_all(&result, "root($1,")
        .replace("mitexsqrt(", "sqrt(")
        .replace("mitexoverbrace(", "overbrace(")
        .replace("mitexunderbrace(", "underbrace(")
        .replace("middle(", "mid(")
        .replace("mitexvec(", "arrow(");
    let out = FENCE.replace_all(&out, r"\$0");
    let out = DIMENSION.replace_all(&out, |c: &Captures<'_>| {
        format!("{}({},{}{}", &c[1], text(&c[2].replace(' ', "")), text(&c[3].replace(' ', "")), &c[4])
    });
    let out = COLOR.replace_all(&out, |c: &Captures<'_>| {
        format!("{}({},", &c[1], text(&c[2].replace(' ', "").to_ascii_lowercase()))
    });
    // MiTeX escapes punctuation for markup. Here the text is already quoted
    // as a string, so retaining the escapes would print e.g. \(가\) in boxes.
    let out = TEXT.replace_all(&out, |c: &Captures<'_>| {
        let s = text(&ESCAPED.replace_all(&c[2], "$1"));
        match &c[1] {
            "bf" => format!("bold({s})"),
            "it" => format!("italic({s})"),
            "sf" => format!("sans({s})"),
            "tt" => format!("mono({s})"),
            _ => s,
        }
    });
    let out = out.trim();
    ensure!(
        !out.is_empty() && !out.contains(['#', '$']) && !out.contains("//") && !out.contains("/*"),
        "지원하지 않는 수식 명령입니다."
    );
    Ok(out.to_owned())
}
