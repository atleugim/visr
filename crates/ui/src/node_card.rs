//! A node of a graph: a card with a logo, a name, a line of details and a status. It is drawn at
//! the graph's zoom, so every measure is scaled.

use gpui::{Div, ElementId, FontWeight, SharedString, Stateful, div, prelude::*, px, svg};

use crate::colors::Colors;
use crate::states::HoverFill;
use crate::status::{StatusMark, status_icon};
use crate::tokens::{RADIUS_LG, RADIUS_MD, TEXT_SM, TEXT_XS};

/// The height of a card at full size.
pub const NODE_HEIGHT: f32 = 56.0;
const PADDING: f32 = 12.0;
/// The gap between the logo, the text and the status.
const GAP: f32 = 10.0;
const LOGO_TILE: f32 = 32.0;
const LOGO_SIZE: f32 = 18.0;
const STATUS_SIZE: f32 = 16.0;
/// Everything in a card's width besides its text, at full size.
pub const NODE_CHROME: f32 = 2.0 * PADDING + LOGO_TILE + STATUS_SIZE + 2.0 * GAP;
/// The size of a card's name, for whoever measures it.
pub const NODE_NAME_SIZE: f32 = TEXT_SM;
/// The weight of a card's name.
pub const NODE_NAME_WEIGHT: FontWeight = FontWeight::MEDIUM;

/// What a card shows.
#[derive(Debug, Clone)]
pub struct NodeCard {
  /// The asset path of its logo or icon.
  pub logo: &'static str,
  pub name: SharedString,
  /// A quieter second line; without it the name is centered.
  pub details: Option<SharedString>,
  /// `None` for a program that reports no status.
  pub status: Option<StatusMark>,
  pub selected: bool,
  /// Whether the card takes the pointer or is only drawn during a fade.
  pub interactive: bool,
  /// Whether a click on it opens something.
  pub opens: bool,
  /// How big it is drawn: 1 is full size.
  pub zoom: f32,
}

/// The card, `width` pixels wide at full size. The caller places it and adds the clicks.
pub fn node_card(
  id: impl Into<ElementId>,
  card: NodeCard,
  width: f32,
  colors: Colors,
) -> Stateful<Div> {
  let zoom = card.zoom;
  let scaled = move |size: f32| px(size * zoom);
  let needs_you = card.status == Some(StatusMark::NeedsYou);
  let ended = card.status == Some(StatusMark::Ended);
  let border = if needs_you {
    colors.status_blocked
  } else if card.selected {
    colors.border_focused
  } else {
    colors.border_input
  };
  let tile = div()
    .size(scaled(LOGO_TILE))
    .flex_none()
    .flex()
    .items_center()
    .justify_center()
    .rounded(scaled(RADIUS_MD))
    .bg(colors.surface_active)
    .child(
      svg()
        .path(SharedString::new_static(card.logo))
        .size(scaled(LOGO_SIZE))
        .text_color(if ended {
          colors.text_muted
        } else {
          colors.text
        }),
    );
  let text = div()
    .flex_1()
    .min_w_0()
    .child(
      div()
        .truncate()
        .text_size(scaled(NODE_NAME_SIZE))
        .line_height(scaled(18.0))
        .font_weight(NODE_NAME_WEIGHT)
        .when(ended, |name| name.text_color(colors.text_muted))
        .child(card.name),
    )
    .children(card.details.map(|details| {
      div()
        .truncate()
        .text_size(scaled(TEXT_XS))
        .line_height(scaled(16.0))
        .text_color(colors.text_muted)
        .child(details)
    }));
  div()
    .id(id)
    .relative()
    .w(scaled(width))
    .h(scaled(NODE_HEIGHT))
    .px(scaled(PADDING))
    .flex()
    .items_center()
    .gap(scaled(GAP))
    .rounded(scaled(RADIUS_LG))
    .bg(colors.surface_raised)
    .shadow_xs()
    .text_color(colors.text)
    .when(card.interactive, |node| {
      if card.opens {
        node.cursor_pointer().child(HoverFill::color(
          colors.surface_raised_hover,
          colors.surface_active,
          scaled(RADIUS_LG),
        ))
      } else {
        node.cursor_grab()
      }
    })
    // The border is drawn over the card, so the selection's thicker one moves nothing. It stays a
    // cue of its own on a card that needs a person, whose color wins.
    .child(
      div()
        .absolute()
        .inset_0()
        .rounded(scaled(RADIUS_LG))
        .border_color(border)
        .map(|edge| {
          if card.selected {
            edge.border_2()
          } else {
            edge.border_1()
          }
        }),
    )
    .child(tile)
    .child(text)
    .child(
      div().size(scaled(STATUS_SIZE)).flex_none().children(
        card
          .status
          .map(|status| status_icon(status, STATUS_SIZE * zoom, colors)),
      ),
    )
}
