use gpui::{
    AppContext, Context, Div, FocusHandle, FontWeight, KeyBinding, Render, Role, ScrollHandle,
    Stateful, Window, actions, div, prelude::*, px, rgb,
};

use crate::{
    audio::{self, Inventory, Output},
    automation::{Command, Phase, Service, Status},
    discord::Presence,
    routing::Fault,
};

const BACKGROUND: u32 = 0x09090B;
const PANEL: u32 = 0x131318;
const BORDER: u32 = 0x2E2B32;
const TEXT: u32 = 0xF5F3EC;
const MUTED: u32 = 0xB7B2A7;
const GOLD: u32 = 0xF2D98A;
const HOVER: u32 = 0x26222A;

actions!(passage, [FocusNext, FocusPrevious]);

enum Snapshot {
    NotStarted,
    Loading,
    Ready {
        default: Option<Output>,
        rows: Vec<OutputRow>,
    },
    Failed(windows::core::HRESULT),
}

struct OutputRow {
    output: Output,
    focus: FocusHandle,
}

pub struct Passage {
    snapshot: Snapshot,
    selected: Option<Output>,
    root_focus: FocusHandle,
    refresh_focus: FocusHandle,
    list_scroll: ScrollHandle,
    refresh_pending: bool,
    service: Option<Service>,
    automation: Status,
    command_error: bool,
}

impl Passage {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.bind_keys([
            KeyBinding::new("tab", FocusNext, None),
            KeyBinding::new("shift-tab", FocusPrevious, None),
        ]);
        let root_focus = cx.focus_handle();
        window.focus(&root_focus, cx);
        let service = Service::start();
        let mut view = Self {
            snapshot: Snapshot::NotStarted,
            selected: None,
            root_focus,
            refresh_focus: cx.focus_handle().tab_stop(true),
            list_scroll: ScrollHandle::new(),
            refresh_pending: false,
            service: None,
            automation: Status::default(),
            command_error: false,
        };
        match service {
            Ok((service, mut updates)) => {
                view.service = Some(service);
                view.automation = *updates.borrow_and_update();
                cx.spawn(async move |entity, cx| {
                    while updates.changed().await.is_ok() {
                        let status = *updates.borrow_and_update();
                        if entity
                            .update(cx, |view, cx| {
                                let refresh =
                                    view.automation.audio_revision != status.audio_revision;
                                view.automation = status;
                                view.command_error = false;
                                if refresh {
                                    view.refresh(cx);
                                }
                                cx.notify();
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                })
                .detach();
            }
            Err(_) => view.automation.phase = Phase::Blocked(Fault::Storage),
        }
        view.refresh(cx);
        view
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if matches!(self.snapshot, Snapshot::Loading) {
            self.refresh_pending = true;
            return;
        }

        self.snapshot = Snapshot::Loading;
        let scan = cx.background_spawn(async { audio::read_inventory() });
        cx.spawn(async move |view, cx| {
            let result = scan.await;
            view.update(cx, |view, cx| {
                view.snapshot = match result {
                    Ok(Inventory { default, outputs }) => {
                        if let Some(selected) = &mut view.selected
                            && let Some(output) =
                                outputs.iter().find(|output| output.id == selected.id)
                        {
                            selected.name.clone_from(&output.name);
                        }
                        let rows = outputs
                            .into_iter()
                            .map(|output| OutputRow {
                                output,
                                focus: cx.focus_handle().tab_stop(true),
                            })
                            .collect();
                        Snapshot::Ready { default, rows }
                    }
                    Err(error) => Snapshot::Failed(error.code()),
                };
                if std::mem::take(&mut view.refresh_pending) {
                    view.refresh(cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn choose(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Snapshot::Ready { rows, .. } = &self.snapshot
            && let Some(row) = rows.get(index)
            && self.selected.as_ref() != Some(&row.output)
        {
            let output = row.output.clone();
            if self.send(Command::Target(output.id.clone()), cx) {
                self.selected = Some(output);
                cx.notify();
            }
        }
    }

    fn send(&mut self, command: Command, cx: &mut Context<Self>) -> bool {
        let sent = self
            .service
            .as_ref()
            .is_some_and(|service| service.send(command));
        self.command_error = !sent;
        cx.notify();
        sent
    }

    fn automation_panel(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let Status {
            presence,
            armed,
            phase,
            can_restore,
            ..
        } = self.automation;
        let discord_status = match presence {
            Presence::Unlinked => "Autorisation Discord requise",
            Presence::Authorizing => "En attente de l’autorisation Discord",
            Presence::Connecting => "Connexion à Discord",
            Presence::Offline => "Discord indisponible",
            Presence::Outside => "Discord · Hors vocal",
            Presence::VoiceConnecting => "Discord · Connexion au vocal",
            Presence::InVoice => "Discord · En vocal",
            Presence::ConsentRequired => "Discord a refusé ou demande une nouvelle autorisation",
            Presence::CredentialError => "Accès au gestionnaire d’identifiants indisponible",
            Presence::ProtocolError => "Discord n’a pas confirmé le suivi vocal",
        };
        let route_status = if self.command_error {
            "Commande non transmise. Réessayez."
        } else {
            match phase {
                Phase::Applied => "Sortie basculée par Aeziol",
                Phase::AlreadyOnTarget => "Windows utilise déjà la destination",
                Phase::Recovery => "Une restauration est en attente",
                Phase::Blocked(Fault::Audio) => "Windows n’a pas confirmé le changement audio",
                Phase::Blocked(Fault::Unavailable) => "Une sortie nécessaire est indisponible",
                Phase::Blocked(Fault::Storage) => "Journal de routage indisponible",
                Phase::Blocked(Fault::Overridden) => "Votre changement de sortie est prioritaire",
                Phase::Idle if armed => "Automatisation armée",
                Phase::Idle => "Automatisation arrêtée",
            }
        };
        let link_button = match presence {
            Presence::Unlinked | Presence::ConsentRequired => {
                Some(("Autoriser Discord", Command::Link))
            }
            Presence::Offline | Presence::CredentialError | Presence::ProtocolError => {
                Some(("Réessayer Discord", Command::Link))
            }
            Presence::Authorizing
            | Presence::Connecting
            | Presence::VoiceConnecting
            | Presence::InVoice
            | Presence::Outside => None,
        };
        let can_arm = self.selected.is_some()
            && self.service.is_some()
            && !can_restore
            && matches!(presence, Presence::InVoice | Presence::Outside)
            && !matches!(phase, Phase::Blocked(Fault::Storage));
        let actions = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .when_some(link_button, |panel, (label, command)| {
                panel.child(automation_button("discord-link", label, command, cx))
            })
            .when(presence != Presence::Unlinked, |panel| {
                let label = if presence == Presence::Authorizing {
                    "Annuler l’autorisation"
                } else {
                    "Oublier l’autorisation"
                };
                panel.child(automation_button(
                    "discord-forget",
                    label,
                    Command::Forget,
                    cx,
                ))
            })
            .when(armed || can_arm, |panel| {
                let label = if armed {
                    "Arrêter"
                } else {
                    "Activer l’automatisation"
                };
                panel.child(automation_button("arm", label, Command::Arm(!armed), cx))
            })
            .when(can_restore, |panel| {
                panel.child(automation_button(
                    "restore",
                    "Restaurer maintenant",
                    Command::Restore,
                    cx,
                ))
            });

        div()
            .id("automation")
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .id("discord-status")
                    .role(Role::Status)
                    .aria_label(discord_status)
                    .text_sm()
                    .child(discord_status),
            )
            .child(
                div()
                    .id("route-status")
                    .role(Role::Status)
                    .aria_label(route_status)
                    .text_sm()
                    .text_color(rgb(MUTED))
                    .child(route_status),
            )
            .child(actions)
    }

    fn reveal_focus(&self, window: &Window) {
        if let Snapshot::Ready { rows, .. } = &self.snapshot
            && let Some(index) = rows.iter().position(|row| row.focus.is_focused(window))
        {
            self.list_scroll.scroll_to_item(index);
        }
    }

    fn route(&self) -> Div {
        let current = match &self.snapshot {
            Snapshot::Ready {
                default: Some(output),
                ..
            } => output.name.as_str(),
            Snapshot::Ready { default: None, .. } => "Aucune sortie par défaut",
            Snapshot::NotStarted | Snapshot::Loading => "Lecture en cours…",
            Snapshot::Failed(_) => "Sortie inconnue",
        };
        let (destination, detail) = match (&self.snapshot, &self.selected) {
            (_, None) => ("Choisir une sortie", None),
            (Snapshot::Ready { rows, default, .. }, Some(selected)) => {
                let detail = destination_detail(
                    selected,
                    rows.iter().map(|row| &row.output),
                    default.as_ref(),
                );
                (selected.name.as_str(), detail)
            }
            (_, Some(selected)) => (selected.name.as_str(), Some("Disponibilité à vérifier")),
        };

        div()
            .flex()
            .items_start()
            .gap_3()
            .child(route_card(
                "current-output",
                "Sortie Windows actuelle",
                current,
                None,
            ))
            .child(
                div()
                    .flex_shrink_0()
                    .mt(px(31.))
                    .w(px(20.))
                    .h(px(1.))
                    .bg(rgb(GOLD)),
            )
            .child(route_card(
                "destination",
                "Destination choisie",
                destination,
                detail,
            ))
    }

    fn refresh_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let refreshing = matches!(self.snapshot, Snapshot::Loading);
        div()
            .id("refresh")
            .role(Role::Button)
            .aria_label("Actualiser les sorties")
            .when(refreshing, |button| {
                button.aria_description("Actualisation en cours")
            })
            .track_focus(&self.refresh_focus)
            .flex_shrink_0()
            .px_3()
            .py_2()
            .rounded_md()
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(BORDER))
            .text_sm()
            .focus_visible(|style| style.border_color(rgb(GOLD)))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(HOVER)))
            .on_click(cx.listener(|view, _, _, cx| view.refresh(cx)))
            .child(if refreshing {
                "Actualisation…"
            } else {
                "Actualiser"
            })
    }

    fn outputs(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let list = div()
            .id("outputs")
            .role(Role::List)
            .aria_label("Sorties audio")
            .flex()
            .flex_col()
            .gap_2()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.list_scroll);

        match &self.snapshot {
            Snapshot::NotStarted | Snapshot::Loading => {
                list.child(message("Recherche des sorties audio Windows…"))
            }
            Snapshot::Failed(code) => list.child(message(format!(
                "Lecture impossible (0x{:08X}). Actualisez pour réessayer.",
                code.0 as u32
            ))),
            Snapshot::Ready { rows, .. } if rows.is_empty() => list.child(message(
                "Aucune sortie de lecture active. Connectez un appareil, puis actualisez.",
            )),
            Snapshot::Ready { rows, default } => {
                list.children(rows.iter().enumerate().map(|(index, row)| {
                    let is_selected = self
                        .selected
                        .as_ref()
                        .is_some_and(|selected| selected.id == row.output.id);
                    let is_current = default
                        .as_ref()
                        .is_some_and(|output| output.id == row.output.id);
                    div()
                        .id(("output", index))
                        .role(Role::Button)
                        .aria_label(row.output.name.clone())
                        .when(is_current, |row| {
                            row.aria_description("Sortie Windows actuelle")
                        })
                        .aria_toggled(if is_selected {
                            gpui::Toggled::True
                        } else {
                            gpui::Toggled::False
                        })
                        .track_focus(&row.focus)
                        .flex()
                        .items_center()
                        .justify_between()
                        .flex_shrink_0()
                        .gap_3()
                        .p_3()
                        .rounded_md()
                        .cursor_pointer()
                        .bg(rgb(if is_selected { 0x272219 } else { PANEL }))
                        .border_1()
                        .border_color(rgb(if is_selected { 0x8B7545 } else { BORDER }))
                        .hover(|style| style.bg(rgb(HOVER)))
                        .focus_visible(|style| style.border_color(rgb(GOLD)))
                        .on_click(cx.listener(move |view, _, _, cx| view.choose(index, cx)))
                        .child(div().min_w_0().flex_1().child(row.output.name.clone()))
                        .children(
                            is_current
                                .then(|| div().text_sm().text_color(rgb(MUTED)).child("Actuelle")),
                        )
                        .children(
                            is_selected
                                .then(|| div().text_sm().text_color(rgb(GOLD)).child("Choisie")),
                        )
                }))
            }
        }
    }
}

impl Render for Passage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let compact = window.viewport_size().width < px(520.);
        div()
            .id("passage")
            .track_focus(&self.root_focus)
            .on_action(cx.listener(|view, _: &FocusNext, window, cx| {
                window.focus_next(cx);
                view.reveal_focus(window);
            }))
            .on_action(cx.listener(|view, _: &FocusPrevious, window, cx| {
                window.focus_prev(cx);
                view.reveal_focus(window);
            }))
            .size_full()
            .flex()
            .flex_col()
            .gap_4()
            .p(px(if compact { 16. } else { 24. }))
            .bg(rgb(BACKGROUND))
            .text_color(rgb(TEXT))
            .font_family("Segoe UI")
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().w(px(32.)).h(px(2.)).mb_1().bg(rgb(GOLD)))
                    .child(
                        div()
                            .id("title")
                            .role(Role::Heading)
                            .aria_label("Passage")
                            .aria_level(1)
                            .text_size(px(32.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Passage"),
                    ),
            )
            .child(self.automation_panel(cx))
            .child(self.route())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Sorties audio"),
                    )
                    .child(self.refresh_button(cx)),
            )
            .child(self.outputs(cx))
    }
}

fn automation_button(
    id: &'static str,
    label: &'static str,
    command: Command,
    cx: &mut Context<Passage>,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .focusable()
        .tab_stop(true)
        .px_3()
        .py_2()
        .rounded_md()
        .border_1()
        .border_color(rgb(BORDER))
        .bg(rgb(PANEL))
        .cursor_pointer()
        .text_sm()
        .hover(|style| style.bg(rgb(HOVER)))
        .focus_visible(|style| style.border_color(rgb(GOLD)))
        .on_click(cx.listener(move |view, _, _, cx| {
            view.send(command.clone(), cx);
        }))
        .child(label)
}

fn destination_detail<'a>(
    selected: &Output,
    mut outputs: impl Iterator<Item = &'a Output>,
    current: Option<&Output>,
) -> Option<&'static str> {
    if !outputs.any(|output| output.id == selected.id) {
        return Some("Sortie indisponible");
    }
    current
        .is_some_and(|output| output.id == selected.id)
        .then_some("Déjà utilisée par Windows")
}

fn route_card(
    id: &'static str,
    label: &'static str,
    value: &str,
    detail: Option<&'static str>,
) -> Stateful<Div> {
    let full_name: gpui::SharedString = value.to_owned().into();
    let tooltip_name = full_name.clone();
    div()
        .id(id)
        .role(Role::Group)
        .aria_label(format!("{label}. {value}"))
        .tooltip(move |_, cx| cx.new(|_| OutputTooltip(tooltip_name.clone())).into())
        .when_some(detail, |card, detail| card.aria_description(detail))
        .flex()
        .flex_col()
        .gap_1()
        .flex_1()
        .min_w_0()
        .min_h(px(76.))
        .p_3()
        .rounded_md()
        .bg(rgb(PANEL))
        .border_1()
        .border_color(rgb(BORDER))
        .child(div().text_sm().text_color(rgb(MUTED)).child(label))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .line_clamp(2)
                .child(full_name),
        )
        .children(detail.map(|detail| div().text_sm().text_color(rgb(GOLD)).child(detail)))
}

struct OutputTooltip(gpui::SharedString);

impl Render for OutputTooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(px(330.))
            .px_3()
            .py_2()
            .rounded_md()
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(BORDER))
            .text_sm()
            .text_color(rgb(TEXT))
            .child(self.0.clone())
    }
}

fn message(value: impl Into<gpui::SharedString>) -> Stateful<Div> {
    let value = value.into();
    div()
        .id("inventory-message")
        .role(Role::Status)
        .aria_label(value.clone())
        .p_3()
        .text_sm()
        .text_color(rgb(MUTED))
        .child(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(id: &str) -> Output {
        Output {
            id: id.into(),
            name: "Casque".into(),
        }
    }

    #[test]
    fn identifies_current_output_by_id_even_with_matching_names() {
        let a = output("a");
        let b = output("b");
        assert_eq!(destination_detail(&a, [&a, &b].into_iter(), Some(&b)), None);
        assert_eq!(
            destination_detail(&b, [&a, &b].into_iter(), Some(&b)),
            Some("Déjà utilisée par Windows"),
        );
    }

    #[test]
    fn unplugged_target_does_not_match_another_device_with_the_same_name() {
        let selected = output("a");
        let other = output("b");
        assert_eq!(
            destination_detail(&selected, [&other].into_iter(), Some(&other)),
            Some("Sortie indisponible"),
        );
    }
}
