use std::path::{Path, PathBuf};

use askama::Template;
use axum::{
    Extension, Form, Router,
    extract::{
        Path as RequestPath, Query, RawForm, State,
        rejection::{QueryRejection, RawFormRejection},
    },
    http::StatusCode,
    middleware,
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use kringkring::i18n::Language;
use serde::Deserialize;

use super::{
    auth::{Access, protect, same_origin},
    live::{self, Cards, Changes},
    locale::Locale,
    page, reasons,
};
use crate::{
    catalog::{self, Catalog},
    orders::{self, EmployeeAction, Error, LineDraft, OrderDraft, Preset, Reason},
    users::{Role, TokenHash},
};

const MENU: &str = "/employee/menu";

#[derive(Template)]
#[template(path = "employee_menu.html")]
struct EmployeeMenu {
    lang: Language,
    data: Catalog,
    cards: Cards,
    composer: Option<Composer>,
    error: Option<&'static str>,
    draft: OrderDraft,
    hidden: Vec<i64>,
    presets: Vec<Preset>,
    default_location: Option<i64>,
}

impl EmployeeMenu {
    fn selected(&self, id: &i64) -> bool {
        self.draft
            .lines
            .iter()
            .any(|line| line.item_id == Some(*id))
    }

    fn modifier(&self, item: &i64, modifier: &i64) -> bool {
        self.draft
            .lines
            .iter()
            .any(|line| line.item_id == Some(*item) && line.modifiers.contains(modifier))
    }

    fn preset_selected(&self, id: &i64) -> bool {
        self.draft
            .lines
            .iter()
            .any(|line| line.preset_id == Some(*id))
    }

    fn custom(&self) -> Option<&str> {
        self.draft
            .lines
            .iter()
            .find_map(|line| line.custom_text.as_deref())
    }

    fn at(&self, id: &i64) -> bool {
        self.draft.location_id.or(self.default_location) == Some(*id)
    }
}

struct Composer {
    item_id: Option<i64>,
    preset_id: Option<i64>,
    title: String,
    custom_text: String,
    allowed_modifiers: Vec<i64>,
    modifiers: Vec<i64>,
    location_id: Option<i64>,
}

impl Composer {
    fn at(&self, id: &i64) -> bool {
        self.location_id == Some(*id)
    }
}

#[derive(Deserialize, Default)]
struct Selection {
    item_id: Option<i64>,
    preset_id: Option<i64>,
    #[serde(default)]
    custom: bool,
}

#[derive(Deserialize)]
struct OrderForm {
    item_id: Option<i64>,
    preset_id: Option<i64>,
    custom_text: Option<String>,
    location_id: Option<i64>,
    #[serde(default)]
    modifiers: Vec<i64>,
    #[serde(default)]
    items: Vec<i64>,
    #[serde(default)]
    presets: Vec<i64>,
    #[serde(default)]
    line_modifiers: Vec<String>,
    #[serde(default)]
    save_preset: bool,
    #[serde(default)]
    note: String,
}

impl OrderForm {
    fn draft(self) -> Option<OrderDraft> {
        let mut lines = Vec::new();
        if self.item_id.is_some() || self.preset_id.is_some() || !self.modifiers.is_empty() {
            if !self.items.is_empty() || !self.presets.is_empty() || !self.line_modifiers.is_empty()
            {
                return None;
            }
            lines.push(LineDraft {
                item_id: self.item_id,
                preset_id: self.preset_id,
                custom_text: self.custom_text,
                modifiers: self.modifiers,
            });
        } else {
            lines.extend(self.items.into_iter().map(|id| LineDraft {
                item_id: Some(id),
                ..LineDraft::default()
            }));
            lines.extend(self.presets.into_iter().map(|id| LineDraft {
                preset_id: Some(id),
                ..LineDraft::default()
            }));
            if let Some(text) = self.custom_text {
                lines.push(LineDraft {
                    custom_text: Some(text),
                    ..LineDraft::default()
                });
            }
            for value in self.line_modifiers {
                let (item, modifier) = value.split_once(':')?;
                let item = item.parse().ok()?;
                let line = lines.iter_mut().find(|line| line.item_id == Some(item))?;
                line.modifiers.push(modifier.parse().ok()?);
            }
        }
        Some(OrderDraft {
            lines,
            location_id: self.location_id,
            note: self.note,
            save_preset: self.save_preset,
        })
    }
}

impl From<Selection> for OrderDraft {
    fn from(selection: Selection) -> Self {
        let lines =
            if selection.item_id.is_some() || selection.preset_id.is_some() || selection.custom {
                vec![LineDraft {
                    item_id: selection.item_id,
                    preset_id: selection.preset_id,
                    custom_text: selection.custom.then(String::new),
                    modifiers: Vec::new(),
                }]
            } else {
                Vec::new()
            };
        Self {
            lines,
            location_id: None,
            note: String::new(),
            save_preset: false,
        }
    }
}

#[derive(Deserialize)]
struct Visibility {
    item_id: Option<i64>,
    preset_id: Option<i64>,
    hidden: bool,
}

async fn visibility(
    State(db): State<PathBuf>,
    Extension(token): Extension<TokenHash>,
    Form(change): Form<Visibility>,
) -> StatusCode {
    tokio::task::spawn_blocking(move || match (change.item_id, change.preset_id) {
        (Some(id), None) => {
            match crate::users::setup::set_item_hidden(&db, token, id, change.hidden) {
                Ok(()) => StatusCode::NO_CONTENT,
                Err(crate::users::setup::Error::Forbidden) => StatusCode::FORBIDDEN,
                Err(crate::users::setup::Error::Internal) => StatusCode::INTERNAL_SERVER_ERROR,
                Err(_) => StatusCode::UNPROCESSABLE_ENTITY,
            }
        }
        (None, Some(id)) => match orders::set_preset_hidden(&db, token, id, change.hidden) {
            Ok(()) => StatusCode::NO_CONTENT,
            Err(Error::Forbidden) => StatusCode::FORBIDDEN,
            Err(Error::Database) => StatusCode::INTERNAL_SERVER_ERROR,
            Err(_) => StatusCode::UNPROCESSABLE_ENTITY,
        },
        _ => StatusCode::UNPROCESSABLE_ENTITY,
    })
    .await
    .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
}

pub(super) fn routes(db: &Path) -> Router<PathBuf> {
    let write = Router::new()
        .route(MENU, post(send))
        .route("/employee/menu/visibility", post(visibility))
        .route("/employee/requests/{id}", post(cancel))
        .route_layer(middleware::from_fn(same_origin));
    protect(
        Router::new()
            .route(MENU, get(index))
            .route("/employee/events", get(events))
            .route("/employee/requests/{id}/cancel", get(reasons::cancel))
            .merge(write),
        db,
        Access::Role(Role::Employee),
    )
}

async fn index(
    State(db): State<PathBuf>,
    Extension(token): Extension<TokenHash>,
    Locale(lang): Locale,
    selection: Result<Query<Selection>, QueryRejection>,
) -> Response {
    let (selection, error) = match selection {
        Ok(Query(selection)) => (selection, None),
        Err(_) => (Selection::default(), Some(Error::Invalid)),
    };
    render(db, token, lang, selection.into(), error).await
}

async fn events(
    State(db): State<PathBuf>,
    Extension(token): Extension<TokenHash>,
    Locale(lang): Locale,
    Extension(changes): Extension<Changes>,
) -> Response {
    live::subscribe(db, token, lang, changes, false)
}

async fn send(
    State(db): State<PathBuf>,
    Extension(token): Extension<TokenHash>,
    Locale(lang): Locale,
    Extension(changes): Extension<Changes>,
    form: Result<RawForm, RawFormRejection>,
) -> Response {
    let parsed = form
        .ok()
        .and_then(|RawForm(bytes)| serde_html_form::from_bytes::<OrderForm>(&bytes).ok())
        .and_then(OrderForm::draft);
    let Some(draft) = parsed else {
        return render(
            db,
            token,
            lang,
            Selection::default().into(),
            Some(Error::Invalid),
        )
        .await;
    };
    let result = tokio::task::spawn_blocking({
        let db = db.clone();
        move || {
            let result = orders::send_order(&db, token, &draft);
            (draft, result)
        }
    })
    .await;
    match result {
        Ok((_, Ok(()))) => {
            changes.publish();
            Redirect::to("/employee/menu#requests").into_response()
        }
        Ok((draft, Err(error))) => render(db, token, lang, draft, Some(error)).await,
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn render(
    db: PathBuf,
    token: TokenHash,
    lang: Language,
    draft: OrderDraft,
    mut error: Option<Error>,
) -> Response {
    let loaded = tokio::task::spawn_blocking(move || {
        let overview = orders::overview(&db, token, lang)?;
        let data = catalog::load(&db, true)?;
        Ok::<_, Error>((overview, data))
    })
    .await;
    let (overview, data) = match loaded {
        Ok(Ok(view)) => view,
        Ok(Err(Error::Forbidden)) => return StatusCode::FORBIDDEN.into_response(),
        _ => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let t = lang.catalog();
    let composer = if let [line] = draft.lines.as_slice() {
        let selection = match (line.item_id, line.preset_id, line.custom_text.as_ref()) {
            (Some(id), None, None) => data
                .items
                .iter()
                .find(|item| item.entry.id == id && !overview.hidden_items.contains(&id))
                .map(|item| (item.entry.name(&lang).to_owned(), item.modifiers.clone())),
            (None, Some(id), None) => overview
                .presets
                .iter()
                .find(|preset| preset.id == id && !preset.hidden)
                .map(|preset| (preset.name.clone(), Vec::new())),
            (None, None, Some(_)) => Some((t.request_custom.to_owned(), Vec::new())),
            _ => None,
        };
        if selection.is_none() && error.is_none() {
            error = Some(Error::Invalid);
        }
        selection.map(|(title, allowed_modifiers)| Composer {
            title,
            allowed_modifiers,
            item_id: line.item_id,
            preset_id: line.preset_id,
            custom_text: line.custom_text.clone().unwrap_or_default(),
            location_id: draft.location_id.or(overview.default_location),
            modifiers: line.modifiers.clone(),
        })
    } else {
        None
    };
    let (status, error) = match error {
        None => (StatusCode::OK, None),
        Some(Error::Forbidden | Error::Paused) => return StatusCode::FORBIDDEN.into_response(),
        Some(Error::Conflict) => (StatusCode::CONFLICT, Some(t.request_changed)),
        Some(Error::Invalid | Error::Reason) => {
            (StatusCode::UNPROCESSABLE_ENTITY, Some(t.request_invalid))
        }
        Some(Error::Location) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Some(t.request_location_required),
        ),
        Some(Error::Limit) => (StatusCode::CONFLICT, Some(t.request_limit)),
        Some(Error::NoStaff) => (StatusCode::SERVICE_UNAVAILABLE, Some(t.no_staff_available)),
        Some(Error::Database) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Some(t.request_unavailable),
        ),
    };
    page(
        status,
        EmployeeMenu {
            lang,
            data,
            cards: Cards::employee(lang, overview.requests),
            composer,
            error,
            draft,
            hidden: overview.hidden_items,
            presets: overview.presets,
            default_location: overview.default_location,
        },
    )
}

#[derive(Deserialize)]
struct CancelForm {
    action: EmployeeAction,
    preset_id: Option<i64>,
    other: Option<String>,
}

async fn cancel(
    State(db): State<PathBuf>,
    Extension(token): Extension<TokenHash>,
    Locale(lang): Locale,
    Extension(changes): Extension<Changes>,
    RequestPath(id): RequestPath<i64>,
    Form(form): Form<CancelForm>,
) -> Response {
    let result = tokio::task::spawn_blocking({
        let db = db.clone();
        move || {
            orders::employee_action(
                &db,
                token,
                id,
                form.action,
                Reason {
                    preset_id: form.preset_id,
                    other: form.other,
                },
            )
        }
    })
    .await;
    match result {
        Ok(Ok(())) => {
            changes.publish();
            Redirect::to("/employee/menu#requests").into_response()
        }
        Ok(Err(Error::Reason)) => reasons::render(db, token, lang, id, false, true).await,
        Ok(Err(Error::Conflict)) => {
            render(
                db,
                token,
                lang,
                Selection::default().into(),
                Some(Error::Conflict),
            )
            .await
        }
        Ok(Err(Error::Forbidden)) => StatusCode::FORBIDDEN.into_response(),
        _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[cfg(test)]
mod tests;
