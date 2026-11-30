use std::collections::HashSet;

use super::{Error, LineDraft, Result, modifier_query, read_modifiers};
use kringkring::i18n::Language;
use rusqlite::{Connection, OptionalExtension, params};

pub(super) struct Line {
    pub item_id: Option<i64>,
    pub custom_text: Option<String>,
    pub modifiers: Vec<i64>,
}

pub(super) fn resolve(db: &Connection, user: i64, drafts: &[LineDraft]) -> Result<Vec<Line>> {
    let mut items = HashSet::new();
    let mut presets = HashSet::new();
    let mut customs = HashSet::new();
    let mut lines = Vec::new();
    for draft in drafts {
        let custom = match (draft.item_id, draft.preset_id, draft.custom_text.as_deref()) {
            (Some(id), None, None) => {
                let active: bool = db.query_row(
                    "SELECT EXISTS (SELECT 1 FROM menu_items WHERE id = ?1 AND active = 1)",
                    [id],
                    |row| row.get(0),
                )?;
                if !active || !items.insert(id) {
                    return Err(Error::Invalid);
                }
                None
            }
            (None, Some(id), None) => {
                if !presets.insert(id) || !draft.modifiers.is_empty() {
                    return Err(Error::Invalid);
                }
                Some(
                    db.query_row(
                        "SELECT name FROM personal_presets WHERE id = ?1 AND user_id = ?2 AND hidden = 0",
                        params![id, user],
                        |row| row.get(0),
                    )
                    .optional()?
                    .ok_or(Error::Invalid)?,
                )
            }
            (None, None, Some(text)) => {
                let text = text.trim();
                if text.is_empty()
                    || text.chars().count() > 80
                    || text.chars().any(char::is_control)
                    || !draft.modifiers.is_empty()
                    || !customs.insert(text.to_owned())
                {
                    return Err(Error::Invalid);
                }
                Some(text.to_owned())
            }
            _ => return Err(Error::Invalid),
        };
        let mut modifiers = HashSet::new();
        for modifier in &draft.modifiers {
            let allowed: bool = db.query_row(
                "SELECT EXISTS (SELECT 1 FROM menu_item_modifiers JOIN modifiers ON modifiers.id = modifier_id
                 WHERE item_id = ?1 AND modifier_id = ?2 AND modifiers.active = 1)",
                params![draft.item_id, modifier],
                |row| row.get(0),
            )?;
            if !modifiers.insert(*modifier) || !allowed {
                return Err(Error::Invalid);
            }
        }
        lines.push(Line {
            item_id: draft.item_id,
            custom_text: custom,
            modifiers: draft.modifiers.clone(),
        });
    }
    Ok(lines)
}

pub(crate) fn hydrate(
    db: &Connection,
    id: i64,
    lang: Language,
) -> rusqlite::Result<(String, Vec<String>)> {
    let mut query = db.prepare(
        "SELECT 0, 0, COALESCE(r.custom_text, m.name_en), COALESCE(r.custom_text, m.name_bn)
         FROM requests r LEFT JOIN menu_items m ON m.id = r.item_id WHERE r.id = ?1
         UNION ALL
         SELECT l.id, l.position, COALESCE(l.custom_text, m.name_en), COALESCE(l.custom_text, m.name_bn)
         FROM request_lines l LEFT JOIN menu_items m ON m.id = l.item_id WHERE l.request_id = ?1
         ORDER BY 2",
    )?;
    let lines = query
        .query_map([id], |row| {
            let en: String = row.get(2)?;
            let bn: String = row.get(3)?;
            Ok((row.get::<_, i64>(0)?, lang.bilingual(&en, &bn).to_owned()))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut first = modifier_query(db)?;
    let mut extras = db.prepare(
        "SELECT name_en, name_bn FROM request_line_modifiers JOIN modifiers ON modifiers.id = modifier_id
         WHERE line_id = ?1 ORDER BY sort_order, modifiers.id",
    )?;
    let mut names = Vec::new();
    let mut modifiers = Vec::new();
    let grouped = lines.len() > 1;
    for (line, name) in lines {
        let values = if line == 0 {
            read_modifiers(&mut first, id, lang)?
        } else {
            read_modifiers(&mut extras, line, lang)?
        };
        for value in values {
            modifiers.push(if grouped {
                format!("{name}: {value}")
            } else {
                value
            });
        }
        names.push(name);
    }
    Ok((names.join(", "), modifiers))
}
