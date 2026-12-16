use std::time::Duration;

use gpui_kit::base::animation::{cubic_bezier, ease_out_cubic};
use gpui_kit::component::Icon;
use gpui_kit::{
    Animation, AnimationElement, AnimationExt as _, AnyElement, ElementId, IntoElement, Styled, Transformation, linear,
    percentage, pulsating_between, px,
};

pub(crate) const DURATION_MICRO: Duration = Duration::from_millis(150);

pub(crate) fn apple_damping_spring() -> impl Fn(f32) -> f32 {
    cubic_bezier(0.16, 1.0, 0.3, 1.0)
}

pub(crate) fn fluid_scroll_spring() -> impl Fn(f32) -> f32 {
    cubic_bezier(0.25, 1.0, 0.5, 1.0)
}

pub(crate) const PAGE_TRANSITION_DURATION: Duration = Duration::from_millis(180);

pub(crate) const TOAST_TRANSITION_DURATION: Duration = Duration::from_millis(240);

pub(crate) const DRAWER_TRANSITION_DURATION: Duration = Duration::from_millis(280);

pub(crate) const LYRICS_TRANSITION_DURATION: Duration = Duration::from_millis(300);

pub(crate) const SPINNER_ROTATION_DURATION: Duration = Duration::from_millis(1000);

pub(crate) const PULSE_DURATION: Duration = Duration::from_millis(1600);

pub(crate) fn page_entrance<E: IntoElement + Styled + 'static>(
    element: E,
    id: impl Into<ElementId>,
) -> AnimationElement<E> {
    element.with_animation(
        id,
        Animation::new(PAGE_TRANSITION_DURATION).with_easing(ease_out_cubic),
        |this, delta| {
            let offset = px(8.0 * (1.0 - delta));
            this.relative().top(offset).opacity(0.40 + 0.60 * delta)
        },
    )
}

pub(crate) fn lyrics_open_entrance<E: IntoElement + Styled + 'static>(
    element: E,
    id: impl Into<ElementId>,
) -> AnimationElement<E> {
    element.with_animation(
        id,
        Animation::new(LYRICS_TRANSITION_DURATION).with_easing(apple_damping_spring()),
        |this, delta| {
            let offset = px(24.0 * (1.0 - delta));
            this.relative().top(offset).opacity(delta.clamp(0.0, 1.0))
        },
    )
}

pub(crate) fn lyrics_close_exit<E: IntoElement + Styled + 'static>(
    element: E,
    id: impl Into<ElementId>,
) -> AnimationElement<E> {
    element.with_animation(
        id,
        Animation::new(LYRICS_TRANSITION_DURATION).with_easing(apple_damping_spring()),
        |this, delta| {
            let offset = px(24.0 * delta);
            this.relative().top(offset).opacity((1.0 - delta).clamp(0.0, 1.0))
        },
    )
}

pub(crate) fn toast_entrance<E: IntoElement + Styled + 'static>(
    element: E,
    id: impl Into<ElementId>,
) -> AnimationElement<E> {
    element.with_animation(
        id,
        Animation::new(TOAST_TRANSITION_DURATION).with_easing(ease_out_cubic),
        |this, delta| {
            let offset = px(12.0 * (1.0 - delta));
            this.top(px(14.0) - offset).opacity(delta)
        },
    )
}

pub(crate) fn drawer_entrance<E: IntoElement + Styled + 'static>(
    element: E,
    id: impl Into<ElementId>,
) -> AnimationElement<E> {
    element.with_animation(
        id,
        Animation::new(DRAWER_TRANSITION_DURATION).with_easing(ease_out_cubic),
        |this, delta| {
            let offset = px(-24.0 * (1.0 - delta));
            this.relative().right(offset).opacity(delta)
        },
    )
}

pub(crate) fn rotating_icon(icon: Icon, id: impl Into<ElementId>) -> AnyElement {
    icon.with_animation(
        id,
        Animation::new(SPINNER_ROTATION_DURATION)
            .repeat()
            .with_easing(linear)
            .with_max_fps(20.0),
        |icon, delta| icon.transform(Transformation::rotate(percentage(delta))),
    )
    .into_any_element()
}

pub(crate) fn pulsating_icon(icon: Icon, id: impl Into<ElementId>) -> AnyElement {
    icon.with_animation(
        id,
        Animation::new(PULSE_DURATION)
            .repeat()
            .with_easing(pulsating_between(0.50, 1.0))
            .with_max_fps(20.0),
        gpui_kit::Styled::opacity,
    )
    .into_any_element()
}
