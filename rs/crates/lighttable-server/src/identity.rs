//! Who sends a request: a person of the organisation, or the service that runs agents and says for whom it acts.

use std::{sync::Arc, time::Duration};

use axum::{
    extract::{FromRequestParts, Request, State},
    http::{HeaderMap, header, request::Parts},
    middleware::Next,
    response::{IntoResponse, Response},
};
use jsonwebtoken::{Algorithm, Validation, decode};
use lighttable_core::access::{Actor, Holder, Person};
use lighttable_directory::Sample;
use lighttable_openid::{KeyError, SigningKeys};
use percent_encoding::percent_decode_str;
use serde::Deserialize;
use url::Url;

use crate::{
    AppState,
    config::SignIn,
    error::{ApiError, ApiResult, ErrorKind},
};

const AUTHORITY: &str = "https://login.microsoftonline.com";
const ADMIN_ROLE: &str = "Lighttable.Admin";
/// An app role for programs: who has it is believed when it names a person or a crew.
const SERVICE_ROLE: &str = "Lighttable.Service";
const TIMEOUT: Duration = Duration::from_secs(15);
/// Percent-encoded JSON that says for whom a service acts.
pub const ACTING_HEADER: &str = "lighttable-acting";
/// How a request says who it comes from when nobody signs in.
const OPEN_PREFIX: &str = "dev:";
const OPEN_SERVICE: &str = "service";

/// Whom a token speaks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Identity {
    Person { person: Person, is_admin: bool },
    Service,
}

/// On whose behalf a request is carried out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    pub actor: Actor,
    pub is_admin: bool,
    /// The sign-in showed that the person belongs to the organisation.
    pub is_member: bool,
    /// A service said who acts.
    pub is_service: bool,
}

impl Caller {
    pub const fn signed_in(actor: Actor, is_admin: bool) -> Self {
        Self {
            actor,
            is_admin,
            is_member: true,
            is_service: false,
        }
    }

    /// The person's ID, or nothing for a crew.
    pub fn person_id(&self) -> Option<&str> {
        match &self.actor.holder {
            Holder::Person(id) => Some(id),
            Holder::Crew(_) => None,
        }
    }
}

/// What a token says.
#[derive(Debug, Deserialize)]
struct Claims {
    oid: String,
    tid: String,
    #[serde(default)]
    sub: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    roles: Vec<String>,
    /// What an app may do for its person: only in access tokens that speak for one.
    #[serde(default)]
    scp: Option<String>,
    /// An optional claim the app registration asks for: 0 for members of the organisation, 1 for guests.
    #[serde(default)]
    acct: Option<u8>,
    /// Only in the ID token of a sign-in that asked for it.
    #[serde(default)]
    nonce: Option<String>,
}

/// The app registration people sign in to.
pub struct Entra {
    pub tenant_id: String,
    pub client_id: String,
    /// The address of Microsoft Entra ID.
    pub authority: String,
    pub http: reqwest::Client,
    keys: SigningKeys,
}

pub enum Authenticator {
    Entra(Box<Entra>),
    /// Everyone says who they are.
    Open(Sample),
}

impl Authenticator {
    pub fn new(sign_in: &SignIn, sample: Sample) -> reqwest::Result<Self> {
        Self::with_authority(sign_in, sample, AUTHORITY)
    }

    /// Like `new`, with another address of Microsoft Entra ID (tests).
    pub fn with_authority(
        sign_in: &SignIn,
        sample: Sample,
        authority: &str,
    ) -> reqwest::Result<Self> {
        let SignIn::Entra {
            tenant_id,
            client_id,
        } = sign_in
        else {
            return Ok(Self::Open(sample));
        };
        let http = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        let metadata = format!("{authority}/{tenant_id}/v2.0/.well-known/openid-configuration");
        let metadata = Url::parse(&metadata).expect("an address");
        Ok(Self::Entra(Box::new(Entra {
            tenant_id: tenant_id.clone(),
            client_id: client_id.clone(),
            authority: authority.to_owned(),
            keys: SigningKeys::new(metadata, http.clone()),
            http,
        })))
    }

    pub async fn identify(&self, headers: &HeaderMap) -> ApiResult<Identity> {
        match self {
            Self::Entra(entra) => {
                let token = bearer(headers).ok_or_else(|| unauthenticated("Sign in first."))?;
                entra.verify(token).await?.into_identity()
            }
            Self::Open(sample) => claimed(sample, bearer(headers)),
        }
    }
}

/// `dev:<person>` or `dev:service`; the first admin when nothing is said.
fn claimed(sample: &Sample, token: Option<&str>) -> ApiResult<Identity> {
    let entry = match token.map(|token| token.strip_prefix(OPEN_PREFIX)) {
        Some(Some(OPEN_SERVICE)) => return Ok(Identity::Service),
        Some(Some(id)) => sample.find(id),
        Some(None) => None,
        None => sample.people.iter().find(|entry| entry.is_admin),
    };
    let entry = entry.ok_or_else(|| unauthenticated("The directory has no such person."))?;
    if entry.person.is_guest {
        return Err(guest());
    }
    Ok(Identity::Person {
        person: Person {
            id: entry.person.id.clone(),
            name: entry.person.name.clone(),
        },
        is_admin: entry.is_admin,
    })
}

impl Entra {
    /// The person of an ID token that answers the sign-in with this nonce; `None` for a renewed sign-in.
    pub async fn signed_in(&self, id_token: &str, nonce: Option<&str>) -> ApiResult<Person> {
        let claims = self.verify(id_token).await?;
        if nonce.is_some() && claims.nonce.as_deref() != nonce {
            return Err(unauthenticated("The answer belongs to another sign-in."));
        }
        claims.into_person()
    }

    async fn verify(&self, token: &str) -> ApiResult<Claims> {
        let key = self.keys.key_of(token).await.map_err(|error| match error {
            KeyError::Refused(why) => unauthenticated(why),
            KeyError::NoKeys => ApiError::new(
                ErrorKind::UnavailableError,
                "Microsoft Entra ID cannot be reached to check the sign-in.",
            ),
        })?;
        let mut validation = Validation::new(Algorithm::RS256);
        validation.validate_nbf = true;
        validation.set_audience(&[&self.client_id]);
        validation.set_issuer(&[format!("{AUTHORITY}/{}/v2.0", self.tenant_id)]);
        validation.set_required_spec_claims(&["exp", "aud", "iss"]);
        let claims = decode::<Claims>(token, &key.decoding, &validation)
            .map_err(|error| unauthenticated(error.to_string()))?
            .claims;
        if claims.tid != self.tenant_id {
            return Err(unauthenticated("The sign-in belongs to another tenant."));
        }
        Ok(claims)
    }
}

impl Claims {
    fn has(&self, role: &str) -> bool {
        self.roles.iter().any(|name| name == role)
    }

    /// Whom an access token speaks for. One without `scp` belongs to a program itself, or is no access token: only for
    /// programs `sub` is the object ID.
    fn into_identity(self) -> ApiResult<Identity> {
        if self.scp.is_none() {
            let is_program = self.sub.as_ref() == Some(&self.oid);
            return if is_program && self.has(SERVICE_ROLE) {
                Ok(Identity::Service)
            } else {
                Err(unauthenticated("The token speaks for no person."))
            };
        }
        let is_admin = self.has(ADMIN_ROLE);
        Ok(Identity::Person {
            person: self.into_person()?,
            is_admin,
        })
    }

    fn into_person(self) -> ApiResult<Person> {
        match self.acct {
            Some(0) => Ok(Person {
                name: self.name.unwrap_or_else(|| self.oid.clone()),
                id: self.oid,
            }),
            Some(_) => Err(guest()),
            None => Err(ApiError::new(
                ErrorKind::PermissionError,
                "The sign-in does not say whether you belong to the organisation. The app registration of Lighttable \
                 needs the optional claim 'acct'.",
            )),
        }
    }
}

fn unauthenticated(why: impl Into<String>) -> ApiError {
    ApiError::new(ErrorKind::AuthenticationError, why)
}

fn guest() -> ApiError {
    ApiError::new(
        ErrorKind::PermissionError,
        "Lighttable is for members of the organisation; guests cannot use it.",
    )
}

/// The token of an `Authorization: Bearer …` header.
pub fn bearer(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ')?;
    scheme
        .eq_ignore_ascii_case("bearer")
        .then(|| token.trim())
        .filter(|token| !token.is_empty())
}

/// For whom a service acts.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Acting {
    Person(Person),
    Crew {
        id: String,
        name: String,
        #[serde(default)]
        started_by: Option<Person>,
    },
}

fn acting(headers: &HeaderMap) -> ApiResult<Actor> {
    let wrong = || {
        ApiError::invalid(format!(
            "A service says for whom it acts: {ACTING_HEADER} holds percent-encoded JSON, {{\"person\": {{id, name}}}} \
             or {{\"crew\": {{id, name, started_by?}}}}."
        ))
    };
    let value = headers.get(ACTING_HEADER).ok_or_else(wrong)?;
    let text = percent_decode_str(value.to_str().map_err(|_| wrong())?)
        .decode_utf8()
        .map_err(|_| wrong())?;
    let actor = match serde_json::from_str(&text).map_err(|_| wrong())? {
        Acting::Person(person) => Actor::person(person),
        Acting::Crew {
            id,
            name,
            started_by,
        } => Actor {
            holder: Holder::Crew(id),
            name,
            started_by,
        },
    };
    if actor.holder.id().is_empty() {
        return Err(wrong());
    }
    Ok(actor)
}

/// Lets people pass, and services that say for whom they act.
pub async fn require_caller(
    State(state): State<Arc<AppState>>,
    request: Request,
    next: Next,
) -> Response {
    let identity = state.authenticator.identify(request.headers()).await;
    let caller = identity.and_then(|identity| match identity {
        Identity::Person { person, is_admin } => {
            Ok(Caller::signed_in(Actor::person(person), is_admin))
        }
        Identity::Service => Ok(Caller {
            actor: acting(request.headers())?,
            is_admin: false,
            is_member: false,
            is_service: true,
        }),
    });
    pass(caller, request, next).await
}

/// Lets only admins pass, and no service on behalf of one.
pub async fn require_admin(
    State(state): State<Arc<AppState>>,
    request: Request,
    next: Next,
) -> Response {
    let identity = state.authenticator.identify(request.headers()).await;
    let caller = identity.and_then(|identity| match identity {
        Identity::Person {
            person,
            is_admin: true,
        } => Ok(Caller::signed_in(Actor::person(person), true)),
        _ => Err(ApiError::new(
            ErrorKind::PermissionError,
            "Only administrators of Lighttable can do this.",
        )),
    });
    pass(caller, request, next).await
}

/// Lets only services pass.
pub async fn require_service(
    State(state): State<Arc<AppState>>,
    request: Request,
    next: Next,
) -> Response {
    match state.authenticator.identify(request.headers()).await {
        Ok(Identity::Service) => next.run(request).await,
        Ok(Identity::Person { .. }) => {
            ApiError::new(ErrorKind::PermissionError, "This is for services.").into_response()
        }
        Err(error) => error.into_response(),
    }
}

async fn pass(caller: ApiResult<Caller>, mut request: Request, next: Next) -> Response {
    match caller {
        Ok(caller) => {
            request.extensions_mut().insert(caller);
            next.run(request).await
        }
        Err(error) => error.into_response(),
    }
}

/// Only routes behind `require_caller` or `require_admin` have one.
impl<S: Send + Sync> FromRequestParts<S> for Caller {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> ApiResult<Self> {
        parts
            .extensions
            .get::<Self>()
            .cloned()
            .ok_or_else(|| unauthenticated("Sign in first."))
    }
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    fn claims(scp: Option<&str>, acct: Option<u8>, roles: &[&str]) -> Claims {
        Claims {
            oid: "ada".to_owned(),
            tid: "tenant".to_owned(),
            name: Some("Ada".to_owned()),
            roles: roles.iter().map(|&role| role.to_owned()).collect(),
            sub: Some(if scp.is_none() && acct.is_none() {
                "ada".to_owned()
            } else {
                "ada-here".to_owned()
            }),
            scp: scp.map(str::to_owned),
            acct,
            nonce: None,
        }
    }

    #[test]
    fn only_members_and_known_services_pass() {
        let member = claims(Some("access"), Some(0), &[ADMIN_ROLE]).into_identity();
        assert!(matches!(
            member,
            Ok(Identity::Person { is_admin: true, .. })
        ));
        let member = claims(Some("access"), Some(0), &[SERVICE_ROLE]).into_identity();
        assert!(
            matches!(
                member,
                Ok(Identity::Person {
                    is_admin: false,
                    ..
                })
            ),
            "no person becomes a service"
        );
        let service = claims(None, None, &[SERVICE_ROLE]).into_identity();
        assert_eq!(service.expect("a service"), Identity::Service);
        let person = claims(None, Some(0), &[SERVICE_ROLE]).into_identity();
        assert!(person.is_err(), "the ID token of a person with that role");
        for (scp, acct) in [
            (Some("access"), Some(1)),
            (Some("access"), None),
            (None, None),
            (None, Some(0)),
        ] {
            let refused = claims(scp, acct, &[ADMIN_ROLE]).into_identity();
            assert!(refused.is_err(), "{scp:?} {acct:?}");
        }
    }

    #[test]
    fn a_service_says_for_whom_it_acts() {
        let read = |text: &str| {
            let mut headers = HeaderMap::new();
            let value = HeaderValue::from_str(text).expect("a header");
            headers.insert(ACTING_HEADER, value);
            acting(&headers)
        };
        let person = read("%7B%22person%22:%7B%22id%22:%22a%22,%22name%22:%22J%C3%B6rg%22%7D%7D");
        assert_eq!(person.expect("a person").name, "Jörg");
        let crew = r#"{"crew":{"id":"c","name":"Crew","started_by":{"id":"a","name":"Ada"}}}"#;
        let crew = read(crew).expect("a crew");
        assert_eq!(crew.holder, Holder::Crew("c".to_owned()));
        assert_eq!(crew.started_by.expect("a person").id, "a");
        for bad in [
            "",
            "{}",
            r#"{"person":{"id":"","name":"x"}}"#,
            r#"{"person":{"id":"a","name":"x"},"crew":{"id":"c","name":"y"}}"#,
            r#"{"crew":{"id":"c","name":"y","admin":true}}"#,
        ] {
            assert!(read(bad).is_err(), "{bad}");
        }
        assert!(acting(&HeaderMap::new()).is_err());
    }

    #[test]
    fn only_bearer_tokens_are_read() {
        let read = |value: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(header::AUTHORIZATION, value.parse().expect("a header"));
            bearer(&headers).map(str::to_owned)
        };
        assert_eq!(read("bearer abc"), Some("abc".to_owned()));
        assert_eq!(read("Basic abc"), None);
        assert_eq!(read("Bearer "), None);
    }
}
