use std::path::PathBuf;
use iced::advanced::{layout, mouse, overlay, renderer, widget::{self, Tree}, Clipboard, Layout, Shell, Widget};
use iced::widget::{column, container, row, text};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};
use crate::ai_context::Attachment;

#[derive(Debug, Clone)]
pub enum Action {
    Attach,
    Reference,
    Remove(usize),
    Drop(Vec<PathBuf>),
    /// Cmd/Ctrl+V in the input: attach a clipboard image, else paste text as usual.
    Paste,
    /// Complete the `@` mention being typed with this project-relative path.
    Mention(String),
}

/// Key bindings shared by the AI panels' inputs: Cmd/Ctrl+Enter sends, and Cmd/Ctrl+V is
/// routed through [`Action::Paste`] so a screenshot on the clipboard becomes an attachment.
pub fn key_binding<M: Clone>(
    key_press: iced::widget::text_editor::KeyPress, send: M, on_action: impl Fn(Action) -> M,
) -> Option<iced::widget::text_editor::Binding<M>> {
    use iced::keyboard::{key::Named, Key};
    use iced::widget::text_editor::{Binding, Status};
    let command = key_press.modifiers.command();
    if command && key_press.key == Key::Named(Named::Enter) {
        Some(Binding::Custom(send))
    } else if command && !key_press.modifiers.alt()
        && matches!(key_press.status, Status::Focused { .. })
        && key_press.key.to_latin(key_press.physical_key) == Some('v')
    {
        Some(Binding::Custom(on_action(Action::Paste)))
    } else {
        Binding::from_key_press(key_press)
    }
}

#[derive(Clone, Copy)]
pub struct Context<'a> {
    pub sources: &'a [PathBuf],
    pub can_reference: bool,
    /// For rendering replies as Markdown in the panel's colors.
    pub theme: &'a iced::Theme,
    /// Files matching the `@` mention being typed.
    pub mentions: &'a [String],
}

/// The message box: one rounded card holding the borderless `editor` (see [`input_style`]) over
/// a row of controls: attach and reference, then the panel's `leading` text (cut off when
/// there is no room) and its `trailing` controls, which end with the send button.
pub fn view<'a, M: Clone + 'a>(
    editor: Element<'a, M>, leading: Element<'a, M>, trailing: Element<'a, M>,
    attachments: &'a [Attachment], context: Context<'a>,
    on_action: impl Fn(Action) -> M + Copy + 'a,
) -> Element<'a, M> {
    let mut chips = column![].spacing(4);
    for (index, attachment) in attachments.iter().enumerate() {
        let name = std::path::Path::new(&attachment.name).file_name()
            .unwrap_or_default().to_string_lossy().into_owned();
        let chip = row![
            text(if attachment.mime.is_some() { "Image" } else { "File" }).size(10),
            text(name).size(12).width(Length::Fill),
            crate::icon_control(lucide_icons::Icon::X, "Remove attachment", Some(on_action(Action::Remove(index))), false),
        ].spacing(6).align_y(iced::Alignment::Center);
        chips = chips.push(iced::widget::tooltip(
            container(chip).padding([2, 6]).style(container::rounded_box),
            text(&attachment.name).size(12), iced::widget::tooltip::Position::Top,
        ));
    }
    // Everything above the input is one column, present only when it has something in it, so
    // the keyed column only ever gains or loses its first child: the one change iced's keyed
    // diff handles while keeping the input's widget state (its focus).
    let mut extras: Vec<Element<'a, M>> = Vec::new();
    if !attachments.is_empty() {
        extras.push(container(crate::scrollbar::scrollable(chips)).max_height(110).into());
    }
    if !context.mentions.is_empty() {
        let mut suggestions = column![text("Attach file").size(11).style(iced::widget::text::secondary)].spacing(1);
        for path in context.mentions {
            suggestions = suggestions.push(iced::widget::button(text(format!("@{path}")).size(12))
                .width(Length::Fill).padding([2, 6]).style(crate::flat_button_style)
                .on_press(on_action(Action::Mention(path.clone()))));
        }
        extras.push(container(suggestions).padding(4).width(Length::Fill).style(container::rounded_box).into());
    }
    let mut content = iced::widget::keyed::Column::new().spacing(6);
    if !extras.is_empty() {
        content = content.push("extras", iced::widget::column(extras).spacing(6));
    }
    let controls = row![
        crate::icon_control(lucide_icons::Icon::Paperclip, "Attach image or file", Some(on_action(Action::Attach)), false),
        crate::icon_control(lucide_icons::Icon::Code, "Reference selection or active file", context.can_reference.then(|| on_action(Action::Reference)), false),
        container(leading).width(Length::Fill).clip(true),
        trailing,
    ].spacing(4).align_y(iced::Alignment::Center);
    content = content.push("input", container(column![editor, controls].spacing(4)).padding(8).width(Length::Fill).style(card_style));
    container(content).width(Length::Fill).into()
}

fn card_style(theme: &Theme) -> container::Style {
    let palette = theme.extended_palette();
    container::Style {
        background: Some(palette.background.weak.color.into()),
        border: iced::Border { color: palette.background.strong.color, width: 1.0, radius: 10.0.into() },
        ..Default::default()
    }
}

/// The message input inside the card: no box of its own.
pub fn input_style(theme: &Theme, status: iced::widget::text_editor::Status) -> iced::widget::text_editor::Style {
    let mut style = iced::widget::text_editor::default(theme, status);
    style.background = iced::Color::TRANSPARENT.into();
    style.border = iced::Border::default();
    style
}

/// The round, filled send (or stop) button that ends the card's controls.
pub fn round_control<'a, M: Clone + 'a>(icon: lucide_icons::Icon, label: &'a str, message: Option<M>) -> Element<'a, M> {
    let glyph: char = icon.into();
    let control = iced::widget::button(container(text(glyph).font(iced::Font::with_name("lucide")).size(14))
        .center_x(Length::Fill).center_y(Length::Fill))
        .width(26).height(26).padding(0).style(round_style).on_press_maybe(message);
    iced::widget::tooltip(control, container(text(label).size(12)).padding([4, 8]).style(container::rounded_box),
        iced::widget::tooltip::Position::FollowCursor).into()
}

fn round_style(theme: &Theme, status: iced::widget::button::Status) -> iced::widget::button::Style {
    use iced::widget::button::Status;
    let palette = theme.extended_palette();
    let (background, text_color) = match status {
        Status::Disabled => (palette.background.strong.color, iced::Color { a: 0.5, ..palette.background.base.text }),
        Status::Hovered | Status::Pressed => (palette.primary.strong.color, palette.primary.strong.text),
        Status::Active => (palette.primary.base.color, palette.primary.base.text),
    };
    iced::widget::button::Style { background: Some(background.into()), text_color, border: iced::Border::default().rounded(13), ..Default::default() }
}

/// Makes the whole AI panel (`content`) take file drops as attachments, outlined while files
/// hover over it. `sources` are the project-tree files being dragged, if any.
pub fn drop_target<'a, M: 'a>(
    content: impl Into<Element<'a, M>>, sources: &'a [PathBuf], on_action: impl Fn(Action) -> M + 'a,
) -> Element<'a, M> {
    Element::new(DropTarget { content: content.into(), sources, on_drop: Some(Box::new(move |paths| on_action(Action::Drop(paths)))) })
}

/// Outlines `content` while files from outside hover over it, to show the drop lands there.
/// The drop itself is not taken: the app opens it (see `handle_raw_drop_event`).
pub fn drop_hint<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(DropTarget { content: content.into(), sources: &[], on_drop: None })
}

/// Intercept drops before the text editor consumes mouse releases. All normal
/// typing, selection, scrolling, focus and overlay behavior passes through.
struct DropTarget<'a, M> {
    content: Element<'a, M>,
    sources: &'a [PathBuf],
    /// `None` only outlines the target.
    on_drop: Option<Box<dyn Fn(Vec<PathBuf>) -> M + 'a>>,
}

#[derive(Default)]
struct State { external_drag: bool }

/// Where the pointer is while files from outside are dragged or dropped. The system sends no
/// mouse events during such a drag, so Iced's cursor still holds the position from before it;
/// the system is asked instead (`os`), where that is possible.
fn drag_pointer(external: bool, os: impl FnOnce() -> Option<iced::Point>, cursor: mouse::Cursor) -> Option<iced::Point> {
    if external { os().or(cursor.position()) } else { cursor.position() }
}

/// The pointer's position in the window, in Iced's logical pixels, straight from the system.
#[cfg(windows)]
fn os_pointer() -> Option<iced::Point> { crate::titlebar::pointer() }

#[cfg(target_os = "macos")]
fn os_pointer() -> Option<iced::Point> {
    use objc2_app_kit::{NSApplication, NSEvent};
    let mtm = objc2::MainThreadMarker::new()?;
    // Screen coordinates, y up; a window's content rectangle is in the same space.
    let mouse = NSEvent::mouseLocation();
    NSApplication::sharedApplication(mtm).windows().iter().filter(|window| window.isVisible()).find_map(|window| {
        let content = window.contentRectForFrameRect(window.frame());
        let (x, y) = (mouse.x - content.origin.x, content.origin.y + content.size.height - mouse.y);
        (x >= 0.0 && y >= 0.0 && x <= content.size.width && y <= content.size.height).then(|| iced::Point::new(x as f32, y as f32))
    })
}

#[cfg(not(any(windows, target_os = "macos")))]
fn os_pointer() -> Option<iced::Point> { None }

fn dropped_paths(event: &Event, over: bool, sources: &[PathBuf]) -> Option<Vec<PathBuf>> {
    if !over { return None; }
    match event {
        Event::Window(iced::window::Event::FileDropped(path)) => Some(vec![path.clone()]),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if !sources.is_empty() => Some(sources.to_vec()),
        _ => None,
    }
}

impl<M> Widget<M, Theme, Renderer> for DropTarget<'_, M> {
    fn tag(&self) -> widget::tree::Tag { widget::tree::Tag::of::<State>() }
    fn state(&self) -> widget::tree::State { widget::tree::State::new(State::default()) }
    fn children(&self) -> Vec<Tree> { vec![Tree::new(&self.content)] }
    fn diff(&self, tree: &mut Tree) { tree.diff_children(std::slice::from_ref(&self.content)); }
    fn size(&self) -> Size<Length> { self.content.as_widget().size() }
    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }
    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn widget::Operation) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }
    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, M>, viewport: &Rectangle) {
        let state = tree.state.downcast_mut::<State>();
        match event {
            Event::Window(iced::window::Event::FileHovered(_)) => { state.external_drag = true; shell.request_redraw(); }
            Event::Window(iced::window::Event::FilesHoveredLeft | iced::window::Event::FileDropped(_)) => { state.external_drag = false; shell.request_redraw(); }
            _ => {}
        }
        if let Some(on_drop) = &self.on_drop {
            let external = matches!(event, Event::Window(iced::window::Event::FileDropped(_)));
            let over = drag_pointer(external, os_pointer, cursor).is_some_and(|point| layout.bounds().contains(point) && viewport.contains(point));
            if let Some(paths) = dropped_paths(event, over, self.sources) {
                shell.publish(on_drop(paths));
                shell.capture_event();
                return;
            }
        }
        self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
    }
    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        if !self.sources.is_empty() && cursor.is_over(layout.bounds()) { mouse::Interaction::Copy }
        else { self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer) }
    }
    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
        let external = tree.state.downcast_ref::<State>().external_drag;
        if (external || !self.sources.is_empty()) && drag_pointer(external, os_pointer, cursor).is_some_and(|point| layout.bounds().contains(point)) {
            use iced::advanced::Renderer as _;
            renderer.fill_quad(renderer::Quad {
                bounds: layout.bounds(),
                border: iced::Border { color: theme.extended_palette().primary.base.color, width: 2.0, radius: 6.0.into() },
                ..Default::default()
            }, iced::Color::TRANSPARENT);
        }
    }
    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &Renderer, viewport: &Rectangle, translation: Vector) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The input as the AI panels build it: the editor over a row of controls.
    fn composer<'a>(
        input: &'a iced::widget::text_editor::Content, mentions: &'a [String], attachments: &'a [Attachment], theme: &'a iced::Theme,
    ) -> Element<'a, ()> {
        let context = Context { sources: &[], can_reference: false, theme, mentions };
        view(iced::widget::text_editor(input).into(), text("Ready").into(), row![].into(), attachments, context, |_| ())
    }

    #[test]
    fn mention_suggestions_or_attachments_coming_or_going_keep_the_input_focused() {
        let input = iced::widget::text_editor::Content::new();
        let theme = iced::Theme::Dark;
        let mentions = vec!["src/main.rs".to_string()];
        let attachments = vec![Attachment { name: "notes.txt".into(), content: String::new(), mime: None }];
        let plain = || composer(&input, &[], &[], &theme);
        assert!(crate::tree_focus::keeps_focus(plain(), composer(&input, &mentions, &[], &theme)));
        assert!(crate::tree_focus::keeps_focus(composer(&input, &mentions, &[], &theme), plain()));
        assert!(crate::tree_focus::keeps_focus(plain(), composer(&input, &[], &attachments, &theme)));
        assert!(crate::tree_focus::keeps_focus(composer(&input, &[], &attachments, &theme), plain()));
    }

    /// Typing `@` with an attachment already shown inserts the suggestions between it and the input.
    #[test]
    fn mention_suggestions_below_attachments_keep_the_input_focused() {
        let input = iced::widget::text_editor::Content::new();
        let theme = iced::Theme::Dark;
        let mentions = vec!["src/main.rs".to_string()];
        let attachments = vec![Attachment { name: "notes.txt".into(), content: String::new(), mime: None }];
        let attached = || composer(&input, &[], &attachments, &theme);
        assert!(crate::tree_focus::keeps_focus(attached(), composer(&input, &mentions, &attachments, &theme)));
        assert!(crate::tree_focus::keeps_focus(composer(&input, &mentions, &attachments, &theme), attached()));
    }

    #[test]
    fn only_drops_inside_the_composer_attach_files() {
        let sources = vec![PathBuf::from("src/main.rs"), PathBuf::from("image.png")];
        let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
        assert_eq!(dropped_paths(&release, true, &sources), Some(sources.clone()));
        assert_eq!(dropped_paths(&release, false, &sources), None);
        assert_eq!(dropped_paths(&release, true, &[]), None);
        let external = Event::Window(iced::window::Event::FileDropped(sources[1].clone()));
        assert_eq!(dropped_paths(&external, true, &[]), Some(vec![sources[1].clone()]));
        assert_eq!(dropped_paths(&external, false, &[]), None);
        assert_eq!(dropped_paths(&Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)), true, &sources), None);
    }

    #[test]
    fn a_file_drag_from_outside_uses_the_systems_pointer_not_the_stale_cursor() {
        let stale = mouse::Cursor::Available(iced::Point::new(10.0, 10.0));
        let real = iced::Point::new(900.0, 400.0);
        assert_eq!(drag_pointer(true, || Some(real), stale), Some(real));
        // Where the system cannot be asked, the cursor is all there is.
        assert_eq!(drag_pointer(true, || None, stale), Some(iced::Point::new(10.0, 10.0)));
        // Ordinary mouse events, a drag from the project tree included, never ask the system.
        assert_eq!(drag_pointer(false, || panic!("not asked"), stale), Some(iced::Point::new(10.0, 10.0)));
        assert_eq!(drag_pointer(false, || None, mouse::Cursor::Unavailable), None);
    }

    #[test]
    fn the_input_has_no_box_of_its_own_and_send_is_a_filled_round_button() {
        use iced::widget::{button, text_editor};
        for theme in [iced::Theme::Light, iced::Theme::Dark] {
            let palette = theme.extended_palette();
            for status in [text_editor::Status::Active, text_editor::Status::Hovered, text_editor::Status::Focused { is_hovered: false }] {
                let input = input_style(&theme, status);
                assert_eq!(input.background, iced::Color::TRANSPARENT.into());
                assert_eq!(input.border.width, 0.0);
                assert_eq!(input.value, text_editor::default(&theme, status).value);
            }
            let card = card_style(&theme);
            assert_eq!(card.background, Some(palette.background.weak.color.into()));
            assert_eq!((card.border.width, card.border.radius), (1.0, iced::border::Radius::from(10.0)));
            let send = round_style(&theme, button::Status::Active);
            assert_eq!(send.background, Some(palette.primary.base.color.into()));
            assert_eq!(send.text_color, palette.primary.base.text);
            assert_eq!(send.border.radius, iced::border::Radius::from(13.0));
            let disabled = round_style(&theme, button::Status::Disabled);
            assert_ne!(disabled.background, send.background);
            assert!(disabled.text_color.a < 1.0);
        }
    }

    /// The panel-wide target and the editor's outline wrap their content without resizing it.
    #[test]
    fn the_drop_target_and_hint_keep_their_contents_size() {
        let panel = || container(text("conversation")).width(Length::Fill).height(Length::Fill);
        let size = Size::new(Length::Fill, Length::Fill);
        assert_eq!(drop_target(panel(), &[], |_| ()).as_widget().size(), size);
        assert_eq!(drop_hint::<()>(panel()).as_widget().size(), size);
    }
}
