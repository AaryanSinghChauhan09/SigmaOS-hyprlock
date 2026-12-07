//! hyprlock.conf parser — lock-screen widget configuration.
//!
//! Format: repeated `name { key = value }` blocks. The same block name may
//! appear multiple times (e.g. several `label` widgets). Values are kept
//! raw — hyprlock accepts `rgb(r, g, b)`, `rgba(...)`, `0xAARRGGBB`,
//! `250, 50` sizes, `$TIME`-style substitutions, font names with spaces.
//!
//! ```text
//! background {
//!     path = /usr/share/backgrounds/wall.png
//!     blur_passes = 3
//! }
//! label {
//!     text = $TIME
//!     font_size = 64
//!     halign = center
//! }
//! ```

/// Errors parsing hyprlock.conf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockError {
    /// Unbalanced braces or malformed header
    BadBlock(usize, String),
    /// `key = value` line outside a block or malformed
    BadLine(usize, String),
    /// No widget blocks at all
    NoBackground,
    /// Empty block name
    EmptyBlockName(usize),
}

impl std::fmt::Display for LockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadBlock(n, m) => write!(f, "line {n}: bad block: {m}"),
            Self::BadLine(n, m) => write!(f, "line {n}: bad line: {m}"),
            Self::NoBackground => write!(f, "no widget blocks configured"),
            Self::EmptyBlockName(n) => write!(f, "line {n}: empty block name"),
        }
    }
}

impl std::error::Error for LockError {}

/// One `name { ... }` block with its key/value pairs in file order.
/// Duplicate keys inside a block keep the first (matching other SigmaOS
/// parsers' first-wins convention).
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub name: String,
    /// (key, raw value) pairs in file order.
    pub pairs: Vec<(String, String)>,
}

impl Block {
    /// Get a value by key.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.pairs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    /// Number of keys.
    pub fn len(&self) -> usize {
        self.pairs.len()
    }

    /// Whether the block has no keys.
    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }
}

/// Parsed hyprlock.conf.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HyprlockConfig {
    /// Blocks in file order (names may repeat).
    pub blocks: Vec<Block>,
}

/// Block names hyprlock understands.
pub const KNOWN_BLOCKS: &[&str] = &[
    "background",
    "input-field",
    "label",
    "shape",
    "image",
    "pam",
    "pam_kwallet",
    "fprint",
    "general",
];

fn strip_comment(line: &str) -> &str {
    match line.find('#') {
        Some(i) if i == 0 || line.as_bytes()[i - 1].is_ascii_whitespace() => &line[..i],
        _ => line,
    }
}

/// Parse hyprlock.conf text.
pub fn parse(text: &str) -> Result<HyprlockConfig, LockError> {
    let mut cfg = HyprlockConfig::default();
    // Stack for nested safety; hyprlock.conf is flat but we still track depth.
    let mut cur: Option<Block> = None;

    for (idx, raw) in text.lines().enumerate() {
        let lineno = idx + 1;
        let line = strip_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        // inline empty block: `name {}` or `name { }`
        if let Some(name) = line.strip_suffix("{}") {
            if cur.is_some() {
                return Err(LockError::BadBlock(lineno, "nested block".into()));
            }
            let name = name.trim();
            if name.is_empty() {
                return Err(LockError::EmptyBlockName(lineno));
            }
            cfg.blocks.push(Block {
                name: name.to_string(),
                pairs: Vec::new(),
            });
            continue;
        }
        if let Some(header) = line.strip_suffix('{') {
            if cur.is_some() {
                return Err(LockError::BadBlock(lineno, "nested block".into()));
            }
            let name = header.trim();
            if name.is_empty() {
                return Err(LockError::EmptyBlockName(lineno));
            }
            cur = Some(Block {
                name: name.to_string(),
                pairs: Vec::new(),
            });
            continue;
        }
        if line == "}" {
            let Some(b) = cur.take() else {
                return Err(LockError::BadBlock(lineno, "unmatched '}'".into()));
            };
            cfg.blocks.push(b);
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            return Err(LockError::BadLine(lineno, line.to_string()));
        };
        let Some(b) = cur.as_mut() else {
            return Err(LockError::BadLine(lineno, "key outside block".into()));
        };
        let key = k.trim().to_string();
        if key.is_empty() {
            return Err(LockError::BadLine(lineno, "empty key".into()));
        }
        if b.get(&key).is_none() {
            b.pairs.push((key, v.trim().to_string()));
        }
    }
    if let Some(b) = cur {
        return Err(LockError::BadBlock(
            text.lines().count(),
            format!("unclosed block '{}'", b.name),
        ));
    }
    Ok(cfg)
}

/// Semantic validation for a full lock config. hyprlock defaults to PAM
/// auth when no pam/pam_kwallet/fprint block is present, and renders
/// without a `background` block (terminal background) — so we only
/// require at least one widget block.
pub fn validate(cfg: &HyprlockConfig) -> Result<(), LockError> {
    if cfg.blocks.is_empty() {
        return Err(LockError::NoBackground);
    }
    Ok(())
}

impl HyprlockConfig {
    /// All blocks with a given name, in file order.
    pub fn blocks_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Block> {
        self.blocks.iter().filter(move |b| b.name == name)
    }

    /// First block with a given name.
    pub fn block(&self, name: &str) -> Option<&Block> {
        self.blocks.iter().find(|b| b.name == name)
    }

    /// Number of blocks.
    pub fn len(&self) -> usize {
        self.blocks.len()
    }

    /// Whether there are no blocks.
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    /// Render back to hyprlock.conf text (canonical spacing).
    pub fn render(&self) -> String {
        let mut out = String::new();
        for b in &self.blocks {
            out.push_str(&format!("{} {{\n", b.name));
            for (k, v) in &b.pairs {
                out.push_str(&format!("    {k} = {v}\n"));
            }
            out.push_str("}\n\n");
        }
        out
    }

    /// Load + validate a hyprlock.conf file.
    pub fn load(path: &std::path::Path) -> Result<Self, LockError> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| LockError::BadLine(0, format!("{}: {e}", path.display())))?;
        let cfg = parse(&text)?;
        validate(&cfg)?;
        Ok(cfg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
background {
    path = /usr/share/backgrounds/wall.png
    blur_passes = 3
    monitor =
}

input-field {
    size = 250, 50
    outer_color = rgb(1, 2, 3)
}

label {
    text = $TIME
    font_size = 64
    halign = center
}

label {
    text = second label
    font_size = 14
}

pam {}
"#;

    #[test]
    fn parses_repeated_blocks() {
        let cfg = parse(SAMPLE).unwrap();
        assert_eq!(cfg.len(), 5);
        let labels: Vec<_> = cfg.blocks_named("label").collect();
        assert_eq!(labels.len(), 2);
        assert_eq!(labels[0].get("text").unwrap(), "$TIME");
        assert_eq!(labels[1].get("font_size").unwrap(), "14");
        // empty value preserved
        assert_eq!(cfg.block("background").unwrap().get("monitor").unwrap(), "");
        validate(&cfg).unwrap();
    }

    #[test]
    fn render_roundtrip() {
        let cfg = parse(SAMPLE).unwrap();
        let cfg2 = parse(&cfg.render()).unwrap();
        assert_eq!(cfg, cfg2);
    }

    #[test]
    fn rejects_bad() {
        assert!(parse("label {\n text = x\n").is_err()); // unclosed
        assert!(parse("}\n").is_err()); // unmatched
        assert!(parse("text = x\n").is_err()); // outside block
        assert!(parse("{\n}\n").is_err()); // empty name
                                           // auth block optional (defaults to pam); empty config rejected
        let empty = HyprlockConfig::default();
        assert_eq!(validate(&empty), Err(LockError::NoBackground));
        let no_auth = parse("background {\n}\n").unwrap();
        validate(&no_auth).unwrap();
    }

    #[test]
    fn first_key_wins() {
        let cfg = parse("label {\n text = a\n text = b\n}\n").unwrap();
        assert_eq!(cfg.block("label").unwrap().get("text").unwrap(), "a");
    }
}
