use base64::Engine as _;
use figcraft_doc::{LetterSpacing, NodeKind};

use super::fonts::resolve_font_family_and_style;
use super::*;

fn paste_and_layout(html: &str) -> (figcraft_doc::Document, NodeId) {
    let mut session = Session::new();
    let res = paste_html(&mut session, &json!({ "html": html })).expect("paste_html failed");
    let root_id = NodeId(res["ids"][0].as_u64().expect("missing root id"));
    let page = session.ds().unwrap().doc.pages[0];
    let doc = session.doc_mut().unwrap();
    figcraft_layout::layout_page(doc, page, &crate::measure::TextMeasure);
    (doc.clone(), root_id)
}

#[test]
fn universal_css_visuals_gradients_shadows_per_side_borders_and_radii() {
    let html = r#"
    <div data-fc-x="0" data-fc-y="0" data-fc-w="300" data-fc-h="120"
         style="background-image:linear-gradient(90deg, rgb(37, 99, 235), rgb(16, 185, 129));border-bottom:2px solid rgb(200, 200, 200);border-top-left-radius:16px;border-bottom-right-radius:8px;box-shadow:rgba(0, 0, 0, 0.25) 0px 8px 24px 0px;width:300px;height:120px">
      <span data-fc-x="16" data-fc-y="16" data-fc-w="120" data-fc-h="20"
            style="color:rgb(255, 255, 255);font-size:14px;text-transform:uppercase;letter-spacing:1.5px;width:120px;height:20px">hello world</span>
    </div>
    "#;

    let (doc, root_id) = paste_and_layout(html);
    let root = doc.node(root_id).unwrap();
    assert!(!root.fills.is_empty(), "linear-gradient fill should be parsed");
    assert_eq!(root.stroke.sides, Some([0.0, 0.0, 2.0, 0.0]), "border-bottom should populate per-side stroke");
    assert_eq!(root.corners.radii, [16.0, 0.0, 8.0, 0.0], "per-corner radii should be preserved");
    assert_eq!(root.effects.len(), 1, "box-shadow should create a DropShadow effect");

    let child = doc.node(root.children[0]).unwrap();
    if let NodeKind::Text(td) = &child.kind {
        assert_eq!(td.characters, "HELLO WORLD");
        assert_eq!(td.style.letter_spacing, LetterSpacing::Pixels(1.5));
    } else {
        panic!("expected text child");
    }
}

#[test]
fn missing_webfont_resolves_to_installed_bold_style() {
    let (family, style, missing_primary) =
        resolve_font_family_and_style(Some("\"WF Visual Sans Variable\", sans-serif"), 600, false);
    assert!(missing_primary.is_some(), "missing webfont should report missing primary family");
    assert!(figcraft_text::has_family(&family), "resolved family `{family}` must exist");
    let weights = figcraft_text::family_style_weights(&family);
    let resolved_w = weights
        .iter()
        .find(|(s, _)| s == &style)
        .map(|(_, w)| *w)
        .expect("resolved style must exist in family");
    assert!(resolved_w >= 550, "expected semibold/bold weight >= 550, got {resolved_w} ({family} {style})");
}

#[test]
fn sequential_pastes_keep_distinct_images_without_overwriting() {
    let mut session = Session::new();
    let img_a = base64::engine::general_purpose::STANDARD.encode(b"fake-image-payload-alpha-111");
    let img_b = base64::engine::general_purpose::STANDARD.encode(b"fake-image-payload-beta-2222");

    let html_a = format!(
        r#"<div data-fc-x="0" data-fc-y="0" data-fc-w="200" data-fc-h="200" style="width:200px;height:200px"><img data-fc-x="0" data-fc-y="0" data-fc-w="200" data-fc-h="200" src="data:image/png;base64,{img_a}" style="width:200px;height:200px" /></div>"#
    );
    let html_b = format!(
        r#"<div data-fc-x="0" data-fc-y="0" data-fc-w="200" data-fc-h="200" style="width:200px;height:200px"><img data-fc-x="0" data-fc-y="0" data-fc-w="200" data-fc-h="200" src="data:image/png;base64,{img_b}" style="width:200px;height:200px" /></div>"#
    );

    let res_a = paste_html(&mut session, &json!({ "html": html_a })).unwrap();
    let res_b = paste_html(&mut session, &json!({ "html": html_b })).unwrap();
    let id_a = NodeId(res_a["ids"][0].as_u64().unwrap());
    let id_b = NodeId(res_b["ids"][0].as_u64().unwrap());

    let doc = &session.ds().unwrap().doc;
    assert_eq!(doc.images.len(), 2, "both pasted images must coexist in doc.images");
    let child_a = doc.node(doc.node(id_a).unwrap().children[0]).unwrap();
    let child_b = doc.node(doc.node(id_b).unwrap().children[0]).unwrap();
    assert_ne!(child_a.fills, child_b.fills, "second paste must not reuse first paste's image key");
}

#[test]
fn missing_condensed_webfont_does_not_wrap_and_collide_with_siblings() {
    let html = r#"
    <div data-fc-x="0" data-fc-y="0" data-fc-w="1280" data-fc-h="280" style="width:1280px;height:280px">
      <h1 data-fc-x="0" data-fc-y="0" data-fc-w="1280" data-fc-h="220"
          style="color:rgb(42, 38, 38);font-size:200px;font-weight:400;font-family:Anton, Arial, sans-serif;text-align:center;line-height:220px;letter-spacing:-4px;text-transform:uppercase;width:1280px;height:220px">Verve Brand</h1>
      <p data-fc-x="240" data-fc-y="230" data-fc-w="800" data-fc-h="50"
         style="color:rgb(42, 38, 38);font-size:18px;text-align:center;width:800px;height:50px">Subheading below</p>
    </div>
    "#;
    let (doc, root_id) = paste_and_layout(html);
    let root = doc.node(root_id).unwrap();
    let h1_id = root.children[0];
    let (_mw, mh) = figcraft_layout::Measure::text_size(&crate::measure::TextMeasure, &doc, h1_id).unwrap();
    assert!(
        mh <= 275.0,
        "fallback display font must fit within single-line browser box instead of wrapping to {mh}px"
    );
}

#[test]
fn complex_grid_cta_banner_keeps_browser_geometry_after_layout() {
    let html = r#"
    <section data-fc-x="0" data-fc-y="0" data-fc-w="1440" data-fc-h="600"
             style="display:grid;grid-template-columns:560px 720px;background-color:rgb(37, 99, 235);width:1440px;height:600px">
      <div data-fc-x="72" data-fc-y="150" data-fc-w="520" data-fc-h="300"
           style="display:flex;flex-direction:column;gap:24px;width:520px;height:300px">
        <h2 data-fc-x="0" data-fc-y="0" data-fc-w="520" data-fc-h="160"
            style="color:rgb(255, 255, 255);font-size:48px;font-weight:700;font-family:&quot;WF Visual Sans&quot;, sans-serif;line-height:52px;width:520px;height:160px">Create and sell custom website templates</h2>
        <div data-fc-x="0" data-fc-y="240" data-fc-w="140" data-fc-h="48"
             style="background-color:rgb(255, 255, 255);border-radius:6px;width:140px;height:48px">
          <span data-fc-x="24" data-fc-y="14" data-fc-w="92" data-fc-h="20"
                style="color:rgb(0, 0, 0);font-size:15px;font-weight:600;width:92px;height:20px">Get started</span>
        </div>
      </div>
      <div data-fc-x="680" data-fc-y="60" data-fc-w="700" data-fc-h="540"
           style="width:700px;height:540px">
        <div data-fc-x="0" data-fc-y="80" data-fc-w="120" data-fc-h="260"
             style="background-color:rgb(255, 255, 255);width:120px;height:260px"></div>
        <div data-fc-x="100" data-fc-y="0" data-fc-w="420" data-fc-h="540"
             style="background-color:rgb(240, 240, 240);width:420px;height:540px"></div>
      </div>
    </section>
    "#;

    let (doc, root_id) = paste_and_layout(html);
    let root = doc.node(root_id).unwrap();
    assert_eq!(root.children.len(), 2);

    let left = doc.node(root.children[0]).unwrap();
    let right = doc.node(root.children[1]).unwrap();
    assert!((left.transform.translation().x - 72.0).abs() <= 3.0);
    assert!((left.transform.translation().y - 150.0).abs() <= 3.0);
    assert!((right.transform.translation().x - 680.0).abs() <= 3.0);
    assert!((right.transform.translation().y - 60.0).abs() <= 3.0);
    assert!(right.transform.translation().y >= 0.0, "right column must not be pushed above banner");
}

#[test]
fn centered_hero_with_search_input_preserves_alignment() {
    let html = r#"
    <div data-fc-x="0" data-fc-y="0" data-fc-w="1280" data-fc-h="320"
         style="display:flex;flex-direction:column;gap:24px;width:1280px;height:320px">
      <h1 data-fc-x="80" data-fc-y="0" data-fc-w="1120" data-fc-h="128"
          style="color:rgb(51, 51, 51);font-size:60px;font-weight:600;text-align:center;line-height:64px;width:1120px;height:128px">Launch a high-performing site</h1>
      <p data-fc-x="140" data-fc-y="152" data-fc-w="1000" data-fc-h="26"
         style="color:rgb(51, 51, 51);font-size:16px;text-align:center;width:1000px;height:26px">Professionally designed templates</p>
      <input data-fc-x="390" data-fc-y="202" data-fc-w="500" data-fc-h="48"
             placeholder="Search all templates"
             style="background-color:rgb(255, 255, 255);border:1px solid rgb(200, 200, 200);border-radius:4px;padding-left:36px;width:500px;height:48px"></input>
    </div>
    "#;

    let (doc, root_id) = paste_and_layout(html);
    let root = doc.node(root_id).unwrap();
    let input = doc.node(root.children[2]).unwrap();
    assert!(
        (input.transform.translation().x - 390.0).abs() <= 3.0,
        "search input must stay centered at x=390, got {}",
        input.transform.translation().x
    );
    assert!(
        (input.transform.translation().y - 202.0).abs() <= 3.0,
        "search input must stay at y=202, got {}",
        input.transform.translation().y
    );
}

#[test]
fn clean_flex_stack_retains_native_auto_layout() {
    let html = r#"
    <div data-fc-x="0" data-fc-y="0" data-fc-w="200" data-fc-h="104"
         style="display:flex;flex-direction:column;gap:12px;width:200px;height:104px">
      <div data-fc-x="0" data-fc-y="0" data-fc-w="200" data-fc-h="24" style="width:200px;height:24px"></div>
      <div data-fc-x="0" data-fc-y="36" data-fc-w="200" data-fc-h="24" style="width:200px;height:24px"></div>
      <div data-fc-x="0" data-fc-y="72" data-fc-w="200" data-fc-h="24" style="width:200px;height:24px"></div>
    </div>
    "#;

    let (doc, root_id) = paste_and_layout(html);
    let root = doc.node(root_id).unwrap();
    assert!(root.layout.is_some(), "clean vertical stack should keep native FigCraft AutoLayout");
    assert!((doc.node(root.children[1]).unwrap().transform.translation().y - 36.0).abs() <= 3.0);
    assert!((doc.node(root.children[2]).unwrap().transform.translation().y - 72.0).abs() <= 3.0);
}

#[test]
fn compact_display_font_and_medium_fallback_match_metrics() {
    let html = r#"
    <div data-fc-x="0" data-fc-y="0" data-fc-w="740" data-fc-h="472"
         style="display:flex;flex-direction:column;gap:30px;align-items:center;background-color:rgb(42, 38, 38);width:740px;height:472px">
      <div data-fc-x="0" data-fc-y="0" data-fc-w="284" data-fc-h="20.8"
           style="color:rgb(255, 255, 255);font-size:16px;font-weight:500;font-family:Inter, Arial, sans-serif;line-height:20.8px;text-transform:uppercase;width:284px;height:20.8px">@ Layout 2026 All Right Reserved</div>
      <h2 data-fc-x="0" data-fc-y="114" data-fc-w="740" data-fc-h="280.5"
          style="color:rgb(255, 255, 255);font-size:85.008px;font-weight:400;font-family:Anton, Arial, sans-serif;text-align:center;line-height:93.5088px;text-transform:uppercase;width:740px;height:280.5px">READY TO ELEVATE YOUR DIGITAL PRESENCE?</h2>
    </div>
    "#;

    let (doc, root_id) = paste_and_layout(html);
    let root = doc.node(root_id).unwrap();
    let meta = doc.node(root.children[0]).unwrap();
    let heading = doc.node(root.children[1]).unwrap();

    let NodeKind::Text(ref meta_td) = meta.kind else {
        panic!("expected meta text");
    };
    let meta_weights = figcraft_text::family_style_weights(&meta_td.style.font_family);
    let meta_w = meta_weights
        .iter()
        .find(|(s, _)| s == &meta_td.style.font_style)
        .map(|(_, w)| *w)
        .expect("meta style must exist");
    assert!(
        meta_w >= 480,
        "Inter 500 fallback should preserve Medium weight instead of Arial 400, got {} {} (weight {})",
        meta_td.style.font_family,
        meta_td.style.font_style,
        meta_w
    );

    let NodeKind::Text(ref h_td) = heading.kind else {
        panic!("expected heading text");
    };
    assert!(
        h_td.style.font_size >= 75.0,
        "compact display heading should stay near full 85px via a condensed face instead of shrinking Arial, got {} {} at {}px",
        h_td.style.font_family,
        h_td.style.font_style,
        h_td.style.font_size
    );
    assert!(
        heading.size().1 <= 320.0,
        "compact display heading must fit near browser height 280.5px without colliding below, got {}px ({} {})",
        heading.size().1,
        h_td.style.font_family,
        h_td.style.font_style
    );
}

#[test]
fn italic_bold_and_semantic_tags_preserve_typography() {
    let html = r#"
    <div data-fc-x="0" data-fc-y="0" data-fc-w="600" data-fc-h="200" style="width:600px;height:200px">
      <em style="font-size:18px;font-family:&quot;Unknown Webfont&quot;, sans-serif;width:200px;height:24px">Italic emphasis</em>
      <strong style="font-size:18px;font-family:&quot;Unknown Webfont&quot;, sans-serif;width:200px;height:24px">Bold strong</strong>
      <p data-fc-x="0" data-fc-y="64" data-fc-w="300" data-fc-h="28"
         style="font-size:20px;font-weight:700;font-style:oblique 12deg;font-family:&quot;Unknown Webfont&quot;, serif;width:300px;height:28px">Bold italic serif</p>
      <em data-fc-x="0" data-fc-y="100" data-fc-w="200" data-fc-h="24"
          style="font-size:18px;font-family:&quot;Unknown Webfont&quot;, sans-serif;width:200px;height:24px">Browser upright em</em>
    </div>
    "#;

    let (doc, root_id) = paste_and_layout(html);
    let root = doc.node(root_id).unwrap();
    assert_eq!(root.children.len(), 4);

    let em_node = doc.node(root.children[0]).unwrap();
    let NodeKind::Text(ref em_td) = em_node.kind else { panic!("expected em text") };
    let em_style_lower = em_td.style.font_style.to_ascii_lowercase();
    assert!(
        em_style_lower.contains("italic") || em_style_lower.contains("oblique"),
        "raw <em> must resolve to an italic face, got {} {}",
        em_td.style.font_family,
        em_td.style.font_style
    );

    let strong_node = doc.node(root.children[1]).unwrap();
    let NodeKind::Text(ref strong_td) = strong_node.kind else { panic!("expected strong text") };
    let strong_w = figcraft_text::family_style_weights(&strong_td.style.font_family)
        .into_iter()
        .find(|(s, _)| s == &strong_td.style.font_style)
        .map(|(_, w)| w)
        .expect("strong style must exist");
    assert!(
        strong_w >= 650,
        "raw <strong> must resolve to bold weight >= 650, got {} {} ({strong_w})",
        strong_td.style.font_family,
        strong_td.style.font_style
    );

    let bi_node = doc.node(root.children[2]).unwrap();
    let NodeKind::Text(ref bi_td) = bi_node.kind else { panic!("expected bold italic text") };
    let bi_lower = bi_td.style.font_style.to_ascii_lowercase();
    assert!(
        bi_lower.contains("italic") || bi_lower.contains("oblique"),
        "bold oblique serif must be italic, got {} {}",
        bi_td.style.font_family,
        bi_td.style.font_style
    );
    let bi_w = figcraft_text::family_style_weights(&bi_td.style.font_family)
        .into_iter()
        .find(|(s, _)| s == &bi_td.style.font_style)
        .map(|(_, w)| w)
        .expect("bold italic style must exist");
    assert!(
        bi_w >= 650,
        "bold oblique serif must be bold >= 650, got {} {} ({bi_w})",
        bi_td.style.font_family,
        bi_td.style.font_style
    );

    let upright_em = doc.node(root.children[3]).unwrap();
    let NodeKind::Text(ref upright_td) = upright_em.kind else { panic!("expected upright em text") };
    let upright_lower = upright_td.style.font_style.to_ascii_lowercase();
    assert!(
        !upright_lower.contains("italic") && !upright_lower.contains("oblique"),
        "browser-captured <em> without font-style:italic must stay upright, got {} {}",
        upright_td.style.font_family,
        upright_td.style.font_style
    );
}
