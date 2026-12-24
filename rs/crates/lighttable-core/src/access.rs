//! Who may do what with an artifact.
//!
//! There are two rights, reading and editing; editing includes sharing, moving the end and deleting. A right belongs
//! to a person, a group of the directory, the whole organisation or a crew of agents. Beside that, a crew holds a
//! *pass* for what somebody gave it in a message: it works exactly as long as the giver has the right.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Right {
    Read,
    /// Also replacing, sharing, moving the end and deleting.
    Edit,
}

impl Right {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Edit => "edit",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [Self::Read, Self::Edit]
            .into_iter()
            .find(|right| right.name() == name)
    }
}

/// Who acts: a person, or the agents of a crew.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum Holder {
    /// The Entra object ID.
    Person(String),
    /// The crew's ID in the service that runs it.
    Crew(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Person {
    /// The Entra object ID.
    pub id: String,
    pub name: String,
}

/// Who acts, with the name they have now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Actor {
    pub holder: Holder,
    pub name: String,
    /// Who started the crew: what it shares needs a person who looks after it.
    pub started_by: Option<Person>,
}

impl Actor {
    pub fn person(person: Person) -> Self {
        Self {
            holder: Holder::Person(person.id),
            name: person.name,
            started_by: None,
        }
    }
}

/// Whom something is shared with.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum Recipient {
    Person(String),
    /// A group of the directory, such as the one behind a team.
    Group(String),
    /// Everyone who belongs to the organisation. Guests do not.
    Organisation,
    Crew(String),
}

impl Recipient {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Person(_) => "person",
            Self::Group(_) => "group",
            Self::Organisation => "organisation",
            Self::Crew(_) => "crew",
        }
    }

    /// Empty for the organisation.
    pub fn id(&self) -> &str {
        match self {
            Self::Person(id) | Self::Group(id) | Self::Crew(id) => id,
            Self::Organisation => "",
        }
    }

    pub fn from_parts(kind: &str, id: &str) -> Option<Self> {
        let id = id.to_owned();
        match kind {
            "person" if !id.is_empty() => Some(Self::Person(id)),
            "group" if !id.is_empty() => Some(Self::Group(id)),
            "crew" if !id.is_empty() => Some(Self::Crew(id)),
            "organisation" => Some(Self::Organisation),
            _ => None,
        }
    }

    /// Whether people can open the artifact through this.
    pub const fn is_people(&self) -> bool {
        !matches!(self, Self::Crew(_))
    }
}

impl Holder {
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Person(_) => "person",
            Self::Crew(_) => "crew",
        }
    }

    pub fn id(&self) -> &str {
        match self {
            Self::Person(id) | Self::Crew(id) => id,
        }
    }

    pub fn from_parts(kind: &str, id: &str) -> Option<Self> {
        match kind {
            "person" => Some(Self::Person(id.to_owned())),
            "crew" => Some(Self::Crew(id.to_owned())),
            _ => None,
        }
    }
}

impl From<Holder> for Recipient {
    fn from(holder: Holder) -> Self {
        match holder {
            Holder::Person(id) => Self::Person(id),
            Holder::Crew(id) => Self::Crew(id),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Grant {
    #[serde(flatten)]
    pub to: Recipient,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mail: Option<String>,
    pub right: Right,
}

/// What a crew may do because of an address in a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Pass {
    pub crew_id: String,
    pub crew_name: String,
    /// Whose right it hangs on.
    pub from: Holder,
    pub from_name: String,
    pub right: Right,
}

/// What the directory said about the people who matter for one question.
#[derive(Debug, Clone, Default)]
pub struct Members {
    known: HashMap<String, Member>,
}

#[derive(Debug, Clone, Default)]
struct Member {
    is_in_organisation: bool,
    groups: HashSet<String>,
}

impl Members {
    pub fn insert(&mut self, person_id: &str, is_in_organisation: bool, groups: HashSet<String>) {
        let member = Member {
            is_in_organisation,
            groups,
        };
        self.known.insert(person_id.to_owned(), member);
    }

    fn reaches(&self, person_id: &str, to: &Recipient) -> bool {
        let member = self.known.get(person_id);
        match to {
            Recipient::Person(id) => id == person_id,
            Recipient::Group(id) => member.is_some_and(|member| member.groups.contains(id)),
            Recipient::Organisation => member.is_some_and(|member| member.is_in_organisation),
            Recipient::Crew(_) => false,
        }
    }
}

/// Everything that decides who may do what with one artifact.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    pub grants: Vec<Grant>,
    pub passes: Vec<Pass>,
    /// The people among them who have no account any more.
    pub gone: HashSet<String>,
}

impl Facts {
    /// The strongest right of somebody. People the directory was not asked about have what they were given by name.
    pub fn right_of(&self, holder: &Holder, members: &Members) -> Option<Right> {
        [Right::Edit, Right::Read]
            .into_iter()
            .find(|right| self.has(holder, *right, members))
    }

    /// Whether somebody has at least this right: by a grant, or by passes that lead back to one. A pass gives no more
    /// than its giver has, and nothing once its giver is gone. Crews can pass an artifact to each other and back, so
    /// everyone is looked at once.
    fn has(&self, holder: &Holder, right: Right, members: &Members) -> bool {
        let mut seen = HashSet::new();
        let mut open = vec![holder];
        while let Some(holder) = open.pop() {
            if !seen.insert(holder) {
                continue;
            }
            if self
                .grants_for(holder, members)
                .any(|grant| grant.right >= right)
            {
                return true;
            }
            let passes = self.passes_to(holder).filter(|pass| pass.right >= right);
            open.extend(passes.map(|pass| &pass.from));
        }
        false
    }

    /// The passes of a crew that can still work.
    fn passes_to<'a>(&'a self, holder: &'a Holder) -> impl Iterator<Item = &'a Pass> {
        self.passes.iter().filter(move |pass| {
            let is_gone = matches!(&pass.from, Holder::Person(id) if self.gone.contains(id));
            !is_gone && matches!(holder, Holder::Crew(id) if *id == pass.crew_id)
        })
    }

    /// The grants that reach somebody.
    pub fn grants_for<'a>(
        &'a self,
        holder: &'a Holder,
        members: &'a Members,
    ) -> impl Iterator<Item = &'a Grant> {
        self.grants.iter().filter(move |grant| match holder {
            Holder::Person(id) => members.reaches(id, &grant.to),
            Holder::Crew(id) => matches!(&grant.to, Recipient::Crew(crew) if crew == id),
        })
    }

    /// The people whose membership can matter for `holder`: themselves, or who gave the crews on the way.
    pub fn people_behind(&self, holder: &Holder) -> HashSet<String> {
        let mut people = HashSet::new();
        let mut crews = HashSet::new();
        let mut open = vec![holder];
        while let Some(holder) = open.pop() {
            match holder {
                Holder::Person(id) => {
                    people.insert(id.clone());
                }
                Holder::Crew(id) => {
                    if crews.insert(id) {
                        open.extend(self.passes_to(holder).map(|pass| &pass.from));
                    }
                }
            }
        }
        people
    }

    pub fn groups(&self) -> HashSet<String> {
        let groups = self.grants.iter().filter_map(|grant| match &grant.to {
            Recipient::Group(id) => Some(id.clone()),
            _ => None,
        });
        groups.collect()
    }

    pub fn is_for_organisation(&self) -> bool {
        self.grants
            .iter()
            .any(|grant| grant.to == Recipient::Organisation)
    }

    /// Whether any person can open it; until then it is private to agents.
    pub fn is_open_to_people(&self) -> bool {
        self.grants.iter().any(|grant| grant.to.is_people())
    }

    /// The people who may edit it by name and have an account. A group does not count: it can be empty.
    pub fn editors(&self) -> impl Iterator<Item = &Grant> {
        self.grants.iter().filter(|grant| {
            let is_there = matches!(&grant.to, Recipient::Person(id) if !self.gone.contains(id));
            is_there && grant.right == Right::Edit
        })
    }

    /// How many can open it beside these editors: people with an account, groups, the organisation, and crews with a
    /// right of their own or a pass that can work. Who is in a group is not looked up: a pass counts that would work
    /// for a member of all of them.
    pub fn others(&self) -> u32 {
        let others = self.grants.iter().filter(|grant| {
            let is_there = !matches!(&grant.to, Recipient::Person(id) if self.gone.contains(id));
            is_there && !(grant.right == Right::Edit && matches!(grant.to, Recipient::Person(_)))
        });
        let has_own = |crew_id: &str| {
            let mut own = self.grants.iter();
            own.any(|grant| matches!(&grant.to, Recipient::Crew(id) if id == crew_id))
        };
        let crews: HashSet<&String> = self.passes.iter().map(|pass| &pass.crew_id).collect();
        let reached = crews.into_iter().filter(|id| {
            let crew = Holder::Crew((*id).clone());
            let mut members = Members::default();
            for person in self.people_behind(&crew) {
                members.insert(&person, true, self.groups());
            }
            !has_own(id) && self.right_of(&crew, &members).is_some()
        });
        u32::try_from(others.count() + reached.count()).unwrap_or(u32::MAX)
    }

    pub fn has_editor(&self) -> bool {
        self.editors().next().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(id: &str) -> Holder {
        Holder::Person(id.to_owned())
    }

    fn crew(id: &str) -> Holder {
        Holder::Crew(id.to_owned())
    }

    fn grant(to: impl Into<Recipient>, right: Right) -> Grant {
        Grant {
            to: to.into(),
            name: String::new(),
            mail: None,
            right,
        }
    }

    fn pass(crew_id: &str, from: Holder, right: Right) -> Pass {
        Pass {
            crew_id: crew_id.to_owned(),
            crew_name: String::new(),
            from,
            from_name: String::new(),
            right,
        }
    }

    fn members() -> Members {
        let mut members = Members::default();
        members.insert("ada", true, HashSet::from(["sales".to_owned()]));
        members.insert("guest", false, HashSet::new());
        members
    }

    #[test]
    fn the_strongest_right_counts() {
        let facts = Facts {
            grants: vec![
                grant(Recipient::Organisation, Right::Read),
                grant(Recipient::Group("sales".to_owned()), Right::Edit),
                grant(person("bob"), Right::Read),
            ],
            passes: vec![],
            ..Facts::default()
        };
        let right = |holder| facts.right_of(&holder, &members());
        assert_eq!(right(person("ada")), Some(Right::Edit));
        assert_eq!(right(person("bob")), Some(Right::Read));
        assert_eq!(right(person("guest")), None);
        assert_eq!(right(person("nobody asked about")), None);
        assert_eq!(right(crew("any")), None, "agents are not the organisation");
    }

    #[test]
    fn a_pass_lives_and_dies_with_its_giver() {
        let mut facts = Facts {
            grants: vec![grant(person("bob"), Right::Read)],
            passes: vec![
                pass("one", person("bob"), Right::Edit),
                pass("two", crew("one"), Right::Read),
            ],
            ..Facts::default()
        };
        let members = members();
        assert_eq!(facts.right_of(&crew("one"), &members), Some(Right::Read));
        assert_eq!(facts.right_of(&crew("two"), &members), Some(Right::Read));
        facts.grants[0].right = Right::Edit;
        assert_eq!(facts.right_of(&crew("one"), &members), Some(Right::Edit));
        assert_eq!(facts.right_of(&crew("two"), &members), Some(Right::Read));
        facts.gone.insert("bob".to_owned());
        assert_eq!(facts.right_of(&crew("one"), &members), None);
        assert_eq!(facts.right_of(&crew("two"), &members), None);
        facts.gone.clear();
        facts.grants.clear();
        assert_eq!(facts.right_of(&crew("one"), &members), None);
        assert_eq!(facts.right_of(&crew("two"), &members), None);
    }

    #[test]
    fn crews_cannot_keep_a_right_alive_among_themselves() {
        let circle = Facts {
            grants: vec![],
            passes: vec![
                pass("one", crew("two"), Right::Edit),
                pass("two", crew("one"), Right::Edit),
                pass("one", crew("one"), Right::Edit),
            ],
            ..Facts::default()
        };
        assert_eq!(circle.right_of(&crew("one"), &members()), None);
        // a way around the circle is still found
        let mut open = circle;
        open.grants.push(grant(person("bob"), Right::Edit));
        open.passes.push(pass("two", person("bob"), Right::Read));
        assert_eq!(open.right_of(&crew("one"), &members()), Some(Right::Read));
        assert_eq!(
            open.people_behind(&crew("one")),
            HashSet::from(["bob".to_owned()])
        );
    }

    #[test]
    fn many_crews_that_passed_it_to_each_other_are_no_work() {
        let names: Vec<String> = (0..60).map(|index| format!("crew {index}")).collect();
        let pairs = names
            .iter()
            .flat_map(|to| names.iter().map(move |from| (to, from)));
        let facts = Facts {
            passes: pairs
                .map(|(to, from)| pass(to, crew(from), Right::Edit))
                .collect(),
            ..Facts::default()
        };
        assert_eq!(facts.right_of(&crew("crew 0"), &members()), None);
    }

    #[test]
    fn a_group_is_no_editor() {
        let group = grant(Recipient::Group("sales".to_owned()), Right::Edit);
        let mut facts = Facts {
            grants: vec![group, grant(crew("one"), Right::Edit)],
            passes: vec![],
            ..Facts::default()
        };
        assert!(facts.is_open_to_people() && !facts.has_editor());
        facts.grants.push(grant(person("ada"), Right::Edit));
        assert!(facts.has_editor());
        facts.gone.insert("ada".to_owned());
        assert!(!facts.has_editor(), "nobody can look after it any more");
        facts.grants.retain(|grant| !grant.to.is_people());
        assert!(!facts.is_open_to_people());
    }
}
