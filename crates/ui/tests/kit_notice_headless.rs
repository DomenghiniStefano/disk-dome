//! What a screen reader is told of the notices and the empty state, read from the Kit window's accessibility tree
//! (`docs/slint.md` › Off-screen tests): InfoBar (`crates/dome-ui/ui/components/notice/info-bar.slint`) and Toast
//! (`crates/dome-ui/ui/components/notice/toast.slint`) are groups named by their text and live regions, polite and
//! assertive for `danger`, their icon named by the kind's word; a toast's buttons are named; a toast that is fading out
//! is no longer live; EmptyState (`crates/dome-ui/ui/components/empty-state/empty-state.slint`) is a group named by its
//! title, described by its description, and a polite live region. Slint 1.19 exposes the live region as a property and
//! no announcement event, so whether Narrator speaks is not tested here. And the Kit's «Toast · working» row works as a
//! screen does: a screen reader closing its notice leaves the focus where it was, F6 reaches the notice and F6 again or
//! Esc gives the focus back to the row's return target (each focus read by the key that follows it).

#![cfg(feature = "kit")]

use std::time::Duration;

use diskdome_ui::generated::{KitSearch, KitWindow};
use diskdome_ui::kit;
use dome_ui_headless::Headless;
use i_slint_backend_testing::{AccessibleLiveness, AccessibleRole, ElementHandle};
use slint::ComponentHandle;
use slint::platform::{Key, PointerEventButton};

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 800;
/// The stack the Kit is built on, as in `tests/kit_headless.rs`.
const KIT_STACK: usize = 8 << 20;
/// Longer than `Motion.fast` (90 ms), the toast's leaving fade.
const FADE: Duration = Duration::from_millis(300);

/// Two turns of the loop: a timer or a change handler is seen in the next one.
fn settle(headless: &mut Headless) {
    headless.frame();
    headless.frame();
}

/// Brings the Kit's sections whose title holds `title` to the top of the page through the Kit's search: in an
/// 800-pixel window the sections further down are not in the accessibility tree (none of these was found without it).
fn show(headless: &mut Headless, kit: &KitWindow, title: &str) {
    kit.global::<KitSearch>().set_query(title.into());
    settle(headless);
}

/// The elements of a role and a name that answer for themselves: Slint's test API also gives a handle for the
/// component's use, which reads no live region.
fn named(
    root: &impl i_slint_backend_testing::ElementRoot,
    role: AccessibleRole,
    label: &str,
) -> Vec<ElementHandle> {
    ElementHandle::find_by_accessible_label(root, label)
        .filter(|element| element.accessible_role() == Some(role))
        .filter(|element| element.accessible_live_region().is_some())
        .collect()
}

/// The one group of that name, as Narrator gets it: its live region and its description.
fn group(
    root: &impl i_slint_backend_testing::ElementRoot,
    label: &str,
) -> (AccessibleLiveness, Option<String>) {
    let found = named(root, AccessibleRole::Groupbox, label);
    let seen: Vec<_> = ElementHandle::find_by_accessible_label(root, label)
        .map(|element| {
            (
                element.accessible_role(),
                element.accessible_live_region(),
                element.id(),
            )
        })
        .collect();
    assert_eq!(found.len(), 1, "one group named «{label}» ({seen:?})");
    let live = found[0]
        .accessible_live_region()
        .expect("a group that answers its live region");
    let description = found[0]
        .accessible_description()
        .map(|text| text.to_string())
        .filter(|text| !text.is_empty());
    (live, description)
}

/// The live regions of the groups of that name, in the tree's order: the card fading out and the one replacing it
/// can share a name.
fn lives(root: &impl i_slint_backend_testing::ElementRoot, label: &str) -> Vec<AccessibleLiveness> {
    named(root, AccessibleRole::Groupbox, label)
        .iter()
        .filter_map(ElementHandle::accessible_live_region)
        .collect()
}

/// A click on the only button a screen reader finds named `label`, where the pointer would land: it takes the focus.
fn press(headless: &mut Headless, kit: &KitWindow, label: &str) {
    let found: Vec<ElementHandle> = ElementHandle::find_by_accessible_label(kit, label)
        .filter(|element| element.accessible_role() == Some(AccessibleRole::Button))
        .collect();
    assert_eq!(found.len(), 1, "one button is named {label}");
    found[0].mock_single_click(PointerEventButton::Left);
    settle(headless);
}

/// A key, and the frames for what it changed.
fn key(headless: &mut Headless, key: Key) {
    headless.press_key(key);
    settle(headless);
}

/// The names of the images inside the one group of that name: a notice's icon says its kind.
fn images(root: &impl i_slint_backend_testing::ElementRoot, label: &str) -> Vec<String> {
    named(root, AccessibleRole::Groupbox, label)[0]
        .query_descendants()
        .match_accessible_role(AccessibleRole::Image)
        .find_all()
        .into_iter()
        .filter_map(|image| image.accessible_label())
        .map(|name| name.to_string())
        .collect()
}

/// One test: the headless platform is installed once per thread.
#[test]
fn notices_and_empty_states_tell_a_screen_reader() {
    std::thread::Builder::new()
        .name("kit".into())
        .stack_size(KIT_STACK)
        .spawn(notices)
        .expect("the Kit's thread starts")
        .join()
        .expect("the Kit's checks pass");
}

fn notices() {
    let mut headless = Headless::install(WIDTH, HEIGHT).expect("headless platform");
    let kit = kit::open().expect("the Kit compiles");
    // The components' words are checked in English whatever the PC's language is.
    slint::select_bundled_translation("en").expect("English is the source");
    kit.show().expect("the Kit shows off screen");
    settle(&mut headless);

    show(&mut headless, &kit, "InfoBar");
    // InfoBar · kinds: each bar a group named by its text, polite, assertive for `danger`; no description; its icon
    // an image named by the kind's word.
    for (text, live, word) in [
        (
            "Gli aggiornamenti dal vivo seguono le modifiche ai file senza una nuova scansione.",
            AccessibleLiveness::Polite,
            "Information",
        ),
        (
            "Senza diritti di amministratore la scansione legge le cartelle una a una ed è più lenta.",
            AccessibleLiveness::Polite,
            "Warning",
        ),
        (
            "L'unità D: è stata rimossa durante la scansione. Ricollegala e riprova.",
            AccessibleLiveness::Assertive,
            "Error",
        ),
        (
            "Scansione di C: completata: 3.789.066 file.",
            AccessibleLiveness::Polite,
            "Done",
        ),
        (
            "E: non è collegata: mostro la scansione delle 14:02. Le azioni sui file sono spente.",
            AccessibleLiveness::Polite,
            "Information",
        ),
        // A given icon keeps the kind's word.
        (
            "«docker_data.vhdx» (48,5 GB) è nascosto dai filtri ed è escluso.",
            AccessibleLiveness::Polite,
            "Information",
        ),
    ] {
        assert_eq!(group(&kit, text), (live, None), "the info bar «{text}»");
        assert_eq!(
            images(&kit, text),
            [word],
            "the info bar «{text}» says its kind"
        );
    }
    // With a title, the name is «title: text».
    assert_eq!(
        group(
            &kit,
            "Modalità lenta: La scansione legge le cartelle una a una."
        ),
        (AccessibleLiveness::Polite, None),
        "an info bar with a title is named «title: text»"
    );

    show(&mut headless, &kit, "Toast · kinds");
    // Toast · kinds and parts: each card a group named by its text, polite, assertive for a `danger` failure; its
    // buttons are named, the `x` by `close-label`.
    let failure = "Impossibile spostare «progetto_finale.mp4»: accesso negato.";
    assert_eq!(
        group(&kit, "Riepilogo salvato: lo trovi in Cronologia."),
        (AccessibleLiveness::Polite, None),
        "an info toast is polite"
    );
    assert_eq!(
        group(&kit, failure),
        (AccessibleLiveness::Assertive, None),
        "a failure is assertive"
    );
    let card = &named(&kit, AccessibleRole::Groupbox, failure)[0];
    let buttons: Vec<String> = card
        .query_descendants()
        .match_accessible_role(AccessibleRole::Button)
        .find_all()
        .into_iter()
        .filter_map(|button| button.accessible_label())
        .map(|name| name.to_string())
        .collect();
    assert_eq!(
        buttons,
        ["Mostra dettagli", "Close"],
        "a toast's action and its x are named"
    );
    assert_eq!(images(&kit, failure), ["Error"], "a toast says its kind");

    show(&mut headless, &kit, "Toast · working");
    // Toast · working: a notice shown is live; once closed its card fades out without being live, then goes. The
    // click on «With Undo» that shows it leaves the focus on that button.
    let shown = "«Vecchie foto» rinominata in «Foto 2019»";
    let result = "3 elementi spostati nel Cestino · 4,2 GB liberati";
    press(&mut headless, &kit, "With Undo");
    assert_eq!(
        group(&kit, shown),
        (AccessibleLiveness::Polite, None),
        "the notice shown is live"
    );
    let close = named(&kit, AccessibleRole::Groupbox, shown)[0]
        .query_descendants()
        .match_accessible_role(AccessibleRole::Button)
        .match_accessible_label("Close")
        .find_first()
        .expect("the notice's x");
    close.invoke_accessible_default_action();
    settle(&mut headless);
    assert_eq!(
        group(&kit, shown),
        (AccessibleLiveness::Off, None),
        "a fading card is not announced again"
    );
    headless.wait(FADE);
    assert!(
        named(&kit, AccessibleRole::Groupbox, shown).is_empty(),
        "then it is gone"
    );
    // A screen reader's invoke does not focus the x, so the notice did not hold the focus and leaves it on «With
    // Undo»: Enter shows that notice again, not «Result»'s (the row's return target).
    key(&mut headless, Key::Return);
    assert_eq!(
        (lives(&kit, shown), lives(&kit, result)),
        (vec![AccessibleLiveness::Polite], vec![]),
        "a screen reader closing the notice leaves the focus where it was"
    );
    // F6 (the row's key handler hands it to the toast) moves the focus to the notice's first button, «Annulla»: Enter
    // chooses it and the notice goes.
    key(&mut headless, Key::F6);
    key(&mut headless, Key::Return);
    assert_eq!(
        lives(&kit, shown),
        [AccessibleLiveness::Off],
        "F6 moves the focus to the notice's first button"
    );
    // The focus it held comes back to «Result»: Enter there shows its notice.
    headless.wait(FADE);
    key(&mut headless, Key::Return);
    assert_eq!(
        lives(&kit, result),
        [AccessibleLiveness::Polite],
        "the focus comes back to the row's return target"
    );
    // F6 into the notice, F6 again gives the focus back and leaves the notice: Enter on «Result» shows it anew (the
    // one it replaces fades out under it); on the notice's x it would close it.
    key(&mut headless, Key::F6);
    key(&mut headless, Key::F6);
    key(&mut headless, Key::Return);
    assert!(
        lives(&kit, result).contains(&AccessibleLiveness::Polite),
        "F6 again gives the focus back ({:?})",
        lives(&kit, result)
    );
    // Esc in the notice F6 reached closes it and gives the focus back too. On a notice with an action, where F6 lands
    // on the action: on the x, whose tooltip shows with the keyboard focus, the first Esc puts the tooltip away.
    press(&mut headless, &kit, "With Undo");
    key(&mut headless, Key::F6);
    key(&mut headless, Key::Escape);
    assert_eq!(
        lives(&kit, shown),
        [AccessibleLiveness::Off],
        "Esc closes the notice F6 reached"
    );
    headless.wait(FADE);
    key(&mut headless, Key::Return);
    assert_eq!(
        lives(&kit, result),
        [AccessibleLiveness::Polite],
        "Esc gives the focus back to the row's return target"
    );

    show(&mut headless, &kit, "EmptyState");
    // EmptyState: a group named by its title, described by its description, polite.
    assert_eq!(
        group(&kit, "No matches"),
        (
            AccessibleLiveness::Polite,
            Some("Nothing matches “*.psd” on C:".to_string())
        ),
        "an empty state is named by its title and described by its description"
    );
}
