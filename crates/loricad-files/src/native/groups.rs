use loricad_core::{EntityId, ObjectGroup};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub(super) struct GroupDto {
    name: String,
    description: String,
    unnamed: bool,
    selectable: bool,
    entities: Vec<u64>,
    children: Vec<String>,
}

impl From<&ObjectGroup> for GroupDto {
    fn from(group: &ObjectGroup) -> Self {
        Self {
            name: group.name.clone(),
            description: group.description.clone(),
            unnamed: group.unnamed,
            selectable: group.selectable,
            entities: group.entities.iter().map(|id| id.0).collect(),
            children: group.children.clone(),
        }
    }
}

impl From<GroupDto> for ObjectGroup {
    fn from(group: GroupDto) -> Self {
        Self {
            name: group.name,
            description: group.description,
            unnamed: group.unnamed,
            selectable: group.selectable,
            entities: group.entities.into_iter().map(EntityId).collect(),
            children: group.children,
        }
    }
}
