//! Asking the app to open the Check Spelling dialog.

use loricad_core::key;
use loricad_core::spell::{SpellChoice, SpellStep};

use super::{Cancelled, Editor, Options, Prompt, Reply, Wants};

impl Editor {
    /// Show the Check Spelling dialog on `step` and wait for the user's
    /// choice. Cancelling the command ends the check with no change.
    pub fn ask_spell(&self, step: SpellStep) -> Result<SpellChoice, Cancelled> {
        let options = Options::<()>::new(key!("Check Spelling"));
        let mut prompt = Prompt::new(Wants::SpellDialog, &options, None);
        prompt.spell = Some(Box::new(step));
        match self.ask(prompt)? {
            Reply::Spell(choice) => Ok(choice),
            _ => Err(Cancelled),
        }
    }
}
