// Short names for the types of the HTTP API; all of them come from the generated schema.

import type { components } from './schema.gen.ts';

type Schemas = components['schemas'];

export type Artifact = Schemas['Summary'];
export type ArtifactDetails = Schemas['Details'];
export type ArtifactFile = Schemas['File'];
export type Contact = Schemas['Contact'];
export type ErrorKind = Schemas['ErrorKind'];
export type Found = Schemas['Found'];
export type Grant = Schemas['Grant'];
export type Pass = Schemas['Pass'];
export type Limits = Schemas['Limits'];
export type Me = Schemas['Me'];
export type OpenPerson = Schemas['OpenPerson'];
export type Overview = Schemas['Overview'];
export type Recipient = Schemas['Recipient'];
export type Right = Schemas['Right'];
export type Sight = Schemas['Sight'];
export type SignInConfig = Schemas['SignInConfig'];
export type SignInMethod = Schemas['SignInMethod'];
export type Terms = Schemas['Terms'];
export type Version = Schemas['Version'];
