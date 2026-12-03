//! Links that run in a loop through three or more clip paths, masks, filters or patterns, or a
//! chain of gradient `href`s that runs into a loop, make usvg 0.48 recurse until the stack
//! overflows (an abort) or loop for ever, so they are refused with an error before it sees them.
//! What usvg already leaves out (a link to its own element, two that link to each other) keeps
//! importing.
// Integration tests: unwrapping and panicking on failure is fine here, unlike in shipped code (AGENTS.md › Robustness).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use pluma_svg::import;

fn svg(body: &str) -> String {
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="20" height="20">{body}</svg>"#)
}

#[test]
fn three_clip_paths_that_clip_one_another_are_refused() {
    let clips = "<clipPath id='a' clip-path='url(#b)'><rect width='5' height='5'/></clipPath>\
                 <clipPath id='b' clip-path='url(#c)'><rect width='5' height='5'/></clipPath>\
                 <clipPath id='c' clip-path='url(#a)'><rect width='5' height='5'/></clipPath>\
                 <rect width='9' height='9' clip-path='url(#a)'/>";
    let e = import(&svg(clips)).unwrap_err().to_string();
    assert!(e.contains("links back to itself"), "{e}");
}

#[test]
fn a_gradient_chain_into_a_loop_is_refused_and_a_plain_loop_is_not() {
    let into = "<linearGradient id='a' xlink:href='#b'/><linearGradient id='b' xlink:href='#a'/>\
                <linearGradient id='c' xlink:href='#a'><stop offset='0'/></linearGradient><rect width='9' height='9' fill='url(#c)'/>";
    assert!(import(&svg(into)).is_err());
    let plain = "<linearGradient id='a' xlink:href='#b'><stop offset='0'/></linearGradient><linearGradient id='b' xlink:href='#a'/>\
                 <rect width='9' height='9' fill='url(#a)'/>";
    import(&svg(plain)).unwrap();
}

#[test]
fn a_pattern_painting_its_shapes_through_the_group_around_it_is_refused() {
    let looped = "<g fill='url(#p)'><pattern id='p' width='4' height='4' patternUnits='userSpaceOnUse'><rect width='2' height='2'/></pattern><rect width='9' height='9'/></g>";
    assert!(import(&svg(looped)).is_err());
}

#[test]
fn what_usvg_leaves_out_keeps_importing() {
    let own = "<clipPath id='a' clip-path='url(#a)'><rect width='5' height='5'/></clipPath><rect width='9' height='9' clip-path='url(#a)'/>";
    import(&svg(own)).unwrap();
    let pair = "<clipPath id='a' clip-path='url(#b)'><rect width='5' height='5'/></clipPath><clipPath id='b' clip-path='url(#a)'><rect width='5' height='5'/></clipPath>\
                <rect width='9' height='9' clip-path='url(#a)'/>";
    import(&svg(pair)).unwrap();
}
