//! `SPELL`: checks the words of the drawing's text against a dictionary and
//! asks about each one it does not know (Change, Change All, Ignore, Ignore
//! All, Add to Dictionary), in the Check Spelling dialog. Only text in the
//! drawing is read, never the interface. The changes are one undo step made
//! when the check ends; Esc ends it with nothing changed.

use std::collections::{BTreeMap, HashMap, HashSet};

use loricad_commands::{Cancelled, Editor, Wording};
use loricad_core::spell::{
    context_of, correct, has_unchecked_script, misspellings, with_slot_text, Item, Language,
    Misspelling, NoDictionary, Place, Slot, SpellChoice, SpellStep, Speller,
};
use loricad_core::{text, EntityId, Point};
use loricad_ui::key;

use crate::defaults::{CommandDefaults, EditorDefaults};
use crate::spell_scope::{items_of, match_case, scope_asked};
use crate::zoom_cmd::{ZoomSlot, ZoomTo};

/// The most suggestions shown for a word.
const SUGGESTIONS: usize = 10;

/// What a check has settled so far, while it goes through the text.
struct Check<'a> {
    ed: &'a Editor,
    defaults: std::sync::Arc<CommandDefaults>,
    /// The dictionaries as the check started.
    dictionaries: std::sync::Arc<loricad_files::spell::Dictionaries>,
    language: Language,
    /// Set when the user picks another language in the dialog: the drawing
    /// is then given it, with the check's other changes.
    picked: Option<Language>,
    /// Words skipped for the rest of the check, in lower case.
    ignored: HashSet<String>,
    /// Words to change wherever they come up, as written.
    replace_all: HashMap<String, String>,
    /// The new contents of each piece of text that was changed.
    edited: BTreeMap<Place, String>,
    changed: usize,
    skipped_script: bool,
    view: Option<ZoomSlot>,
    shown: Option<EntityId>,
}

/// `SPELL`.
pub(crate) fn spell(ed: &mut Editor, view: Option<ZoomSlot>) -> Result<(), Cancelled> {
    let choice = scope_asked(ed)?;
    let items = items_of(ed, choice)?;
    if items.is_empty() {
        ed.say(key!("There is no text to check."));
        return Ok(());
    }
    let defaults = ed.defaults();
    let dictionaries = defaults.dictionaries.get();
    let drawing = ed.read(|doc| doc.properties().spell_language.clone())?;
    let language = defaults
        .spell
        .get()
        .language_in_use(&drawing, &dictionaries)
        .ok_or(Cancelled)?;
    let mut check = Check {
        ed,
        defaults,
        dictionaries,
        language,
        picked: None,
        ignored: HashSet::new(),
        replace_all: HashMap::new(),
        edited: BTreeMap::new(),
        changed: 0,
        skipped_script: false,
        view,
        shown: None,
    };
    let outcome = check.run(&items);
    check.unshow();
    outcome?;
    check.finish()
}

impl Check<'_> {
    fn run(&mut self, items: &[Item]) -> Result<(), Cancelled> {
        for (n, item) in items.iter().enumerate() {
            if has_unchecked_script(&item.contents) {
                self.skipped_script = true;
            }
            match self.item(item, n, items.len())? {
                Step::Next => {}
                Step::Stop => break,
                Step::NoDictionary(language) => {
                    self.ed.say(Wording::new(
                        key!("There is no dictionary for %{language}."),
                        &[("language", language.code())],
                    ));
                    break;
                }
            }
        }
        Ok(())
    }

    /// Settle every word of one piece of text.
    fn item(&mut self, item: &Item, n: usize, total: usize) -> Result<Step, Cancelled> {
        let mut contents = item.contents.clone();
        let mut from = 0;
        loop {
            let found = match self.next_mistake(item, &contents, from) {
                Ok(found) => found,
                Err(NoDictionary(language)) => return Ok(Step::NoDictionary(language)),
            };
            let Some(m) = found else { break };
            let range = m.word.range.clone();
            if let Some(new) = self.replace_all.get(&m.word.text).cloned() {
                from = self
                    .change(item, &mut contents, &range, &new)
                    .unwrap_or(range.end);
                continue;
            }
            self.show(item.place.id)?;
            let step = self.step(item, &contents, &m, n, total);
            match self.ed.ask_spell(step)? {
                SpellChoice::Change(new) => {
                    from = self
                        .change(item, &mut contents, &range, &new)
                        .unwrap_or(range.end);
                }
                SpellChoice::ChangeAll(new) => {
                    self.replace_all.insert(m.word.text.clone(), new.clone());
                    from = self
                        .change(item, &mut contents, &range, &new)
                        .unwrap_or(range.end);
                }
                SpellChoice::Ignore => from = range.end,
                SpellChoice::IgnoreAll => {
                    self.ignored.insert(m.word.text.to_lowercase());
                    from = range.end;
                }
                SpellChoice::Add => {
                    let (language, word) = (self.language.clone(), m.word.text.clone());
                    self.defaults
                        .spell
                        .change(|memory| memory.add(&language, &word));
                    from = range.end;
                }
                SpellChoice::Language(language) => {
                    let code = language.code().to_owned();
                    self.defaults
                        .spell
                        .change(|memory| memory.language = Some(code));
                    self.picked = Some(language.clone());
                    self.language = language;
                    from = 0;
                }
                SpellChoice::Stop => {
                    self.keep(item, contents);
                    return Ok(Step::Stop);
                }
            }
        }
        self.keep(item, contents);
        Ok(Step::Next)
    }

    /// The first word at or after `from` that is not known.
    fn next_mistake(
        &self,
        item: &Item,
        contents: &str,
        from: usize,
    ) -> Result<Option<Misspelling>, NoDictionary> {
        let memory = self.defaults.spell.get();
        let ignored = |word: &str| {
            self.ignored.contains(&word.to_lowercase()) || memory.knows(&self.language, word)
        };
        let found = misspellings(
            item.place,
            contents,
            item.form,
            &self.language,
            &*self.dictionaries,
            memory.token_options(),
            &ignored,
        )?;
        Ok(found.into_iter().find(|m| m.word.range.start >= from))
    }

    /// What the dialog shows for `m`.
    fn step(
        &self,
        item: &Item,
        contents: &str,
        m: &Misspelling,
        n: usize,
        total: usize,
    ) -> SpellStep {
        let range = &m.word.range;
        let plain = |r: std::ops::Range<usize>| match item.form {
            loricad_core::spell::TextForm::Plain => contents.get(r).unwrap_or("").to_owned(),
            loricad_core::spell::TextForm::Formatted => text::plain_text_of(contents, r),
        };
        let (before, word, after) = (
            plain(0..range.start),
            m.word.text.clone(),
            plain(range.end..contents.len()),
        );
        let joined = format!("{before}{word}{after}");
        let (before, after) = context_of(&joined, before.len()..before.len() + word.len());
        let suggestions = self
            .dictionaries
            .suggest(&self.language, &m.word.lookup_form(), SUGGESTIONS)
            .into_iter()
            .map(|s| match_case(&word, &s))
            .collect();
        let languages = self
            .dictionaries
            .infos()
            .into_iter()
            .map(|i| (i.language, i.name))
            .collect();
        SpellStep {
            word,
            before,
            after,
            suggestions,
            language: self.language.clone(),
            languages,
            done: n,
            total,
        }
    }

    /// Put `new` where `range` is in `contents`. Returns where to look on
    /// from, or `None` when the text refuses (a word cut by a formatting
    /// group), which says so.
    fn change(
        &mut self,
        item: &Item,
        contents: &mut String,
        range: &std::ops::Range<usize>,
        new: &str,
    ) -> Option<usize> {
        match correct(contents, item.form, range.clone(), new) {
            Ok(done) => {
                let end = (range.end + done.len()).saturating_sub(contents.len());
                *contents = done;
                self.changed += 1;
                Some(end)
            }
            Err(why) => {
                self.ed.say(Wording::new(
                    key!("That word was not changed: %{why}."),
                    &[("why", &why.to_string())],
                ));
                None
            }
        }
    }

    fn keep(&mut self, item: &Item, contents: String) {
        if contents != item.contents {
            self.edited.insert(item.place, contents);
        }
    }

    /// Select the object the word is in and bring it into view.
    fn show(&mut self, id: EntityId) -> Result<(), Cancelled> {
        if self.shown == Some(id) {
            return Ok(());
        }
        self.unshow();
        self.ed.select(vec![id]);
        self.shown = Some(id);
        let Some(view) = &self.view else {
            return Ok(());
        };
        let bounds = self
            .ed
            .read(move |doc| doc.object(id).map(|o| o.bounds()))?;
        if let Some(b) = bounds.filter(|b| b.is_finite()) {
            // Room round it, so the text is seen among its neighbours.
            let pad = (b.max.x - b.min.x).max(b.max.y - b.min.y).max(1e-6);
            let to = ZoomTo::Window(
                Point::new(b.min.x - pad, b.min.y - pad),
                Point::new(b.max.x + pad, b.max.y + pad),
            );
            if let Ok(mut slot) = view.lock() {
                *slot = Some(to);
            }
        }
        Ok(())
    }

    fn unshow(&mut self) {
        if let Some(id) = self.shown.take() {
            self.ed.deselect(vec![id]);
        }
    }

    /// Write the changes as one undo step and say what was done.
    fn finish(&mut self) -> Result<(), Cancelled> {
        let mut by_object: BTreeMap<EntityId, Vec<(Slot, String)>> = BTreeMap::new();
        for (place, contents) in std::mem::take(&mut self.edited) {
            by_object
                .entry(place.id)
                .or_default()
                .push((place.slot, contents));
        }
        let picked = self.picked.take().map(|l| l.code().to_owned());
        if !by_object.is_empty() || picked.is_some() {
            self.ed.transaction("Spell", move |tx| {
                if let Some(code) = picked {
                    let mut properties = tx.document().properties().clone();
                    if properties.spell_language != code {
                        properties.spell_language = code;
                        tx.perform(loricad_commands::SetProperties::new(properties));
                    }
                }
                for (id, slots) in by_object {
                    tx.modify(id, |entity| {
                        let mut now = entity.clone();
                        for (slot, contents) in &slots {
                            if let Some(next) = with_slot_text(&now, *slot, contents.clone()) {
                                now = next;
                            }
                        }
                        now
                    });
                }
                Ok(())
            })?;
        }
        if self.changed > 0 {
            self.ed.say(Wording::count(
                self.changed,
                key!("Changed %{count} word."),
                key!("Changed %{count} words."),
            ));
        } else {
            self.ed.say(key!("The spelling check is finished."));
        }
        if self.skipped_script {
            self.ed.say(key!(
                "Some text is in a script this check cannot read word by word, and was skipped."
            ));
        }
        Ok(())
    }
}

enum Step {
    Next,
    Stop,
    NoDictionary(Language),
}

#[cfg(test)]
#[path = "spell_cmd_tests.rs"]
mod tests;
