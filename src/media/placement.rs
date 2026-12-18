//! Optional metadata on the Markdown *caption*, not on the asset path. This
//! keeps every occurrence independent and lets v1 history use ordinary Text
//! deltas (including for repeated pictures and edits of a shared OCR figure).
use super::FIGURE;
use anyhow::{Result, ensure};
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct Placement {
    pub width_percent: Option<u8>,
    pub align: &'static str,
    pub original: Option<String>,
}
impl Default for Placement {
    fn default() -> Self {
        Self { width_percent: None, align: "center", original: None }
    }
}
impl Placement {
    pub fn auto_ratio(&self, q: &crate::model::Region, g: &super::Graphic) -> f64 {
        let original = self.original.as_ref().and_then(|name| {
            let size = q.figures()["items"][name]["size"][0].as_f64()?;
            let full = q.figures()["source_size"][0].as_f64()?;
            (full > 0.).then_some(size / full)
        });
        g.ratio.or(original).unwrap_or(if g.ext == "svg" { 0.58 } else { 0.82 }).clamp(0.06, 0.96)
    }
    const MARK: &'static str = "|arbor:";
    pub fn parse(caption: &str) -> (&str, Self) {
        let Some((label, meta)) = caption.rsplit_once(Self::MARK) else {
            return (caption, Self::default());
        };
        let mut parts = meta.splitn(3, ':');
        let mut layout = Self::default();
        if let (Some(Ok(w)), Some(a), Some(original)) =
            (parts.next().map(str::parse::<u8>), parts.next(), parts.next())
            && layout.update(Some(w), Some(a)).is_ok()
            && (original.is_empty() || FIGURE.is_match(original))
        {
            layout.original = (!original.is_empty()).then(|| original.to_owned());
            return (label, layout);
        }
        (caption, Self::default())
    }
    pub fn update(&mut self, width: Option<u8>, align: Option<&str>) -> Result<()> {
        if let Some(w) = width {
            ensure!(w <= 100, "그림 너비는 1~100% 또는 자동(0)입니다.");
            self.width_percent = (w != 0).then_some(w);
        }
        if let Some(a) = align {
            self.align = match a {
                "left" => "left",
                "center" => "center",
                "right" => "right",
                _ => anyhow::bail!("그림 정렬을 확인하세요."),
            };
        }
        Ok(())
    }
    pub fn markdown(&self, label: &str, src: &str) -> String {
        let meta = if self.width_percent.is_none() && self.align == "center" && self.original.is_none() {
            String::new()
        } else {
            format!(
                "{}{}:{}:{}",
                Self::MARK,
                self.width_percent.unwrap_or(0),
                self.align,
                self.original.as_deref().unwrap_or("")
            )
        };
        format!("![{label}{meta}]({src})")
    }
}
