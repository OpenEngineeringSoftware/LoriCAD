use loricad_core::EntityId;

use super::{Answer, Cancelled, Editor, Hint, Options, Reply, Wants};

impl Editor {
    /// Select objects or answer one of the supplied options.
    pub fn ask_selection_option(
        &self,
        options: Options<Vec<EntityId>>,
    ) -> Result<Answer<Vec<EntityId>>, Cancelled> {
        self.ask_value(
            Wants::Selection,
            &options,
            |_| Hint::Text(String::new()),
            |reply| match reply {
                Reply::Selection(ids) => Some(ids),
                _ => None,
            },
        )
    }
}
