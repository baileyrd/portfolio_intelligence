# Portfolio identity and evidence semantics — design draft 2

Mill Board #1017 / M0.3. This specifies the M1 follow-on model; it does not add runtime types, ingestion, storage migrations or a canonical portfolio decision. The [illustrative schema](identity-evidence.schema.json) and [examples](examples/identity-evidence.json) are a separate design family, `portfolio-semantics-draft-2`. They are NOT accepted by the executable v1 snapshot reader. Draft acceptance remains subject to independent review.

## Identity

An identity is the pair `(registry_id, id)`, with a fixed entity kind. IDs are nonempty opaque strings, unique across all entities in that registry, never reused or derived from names, paths, URLs, labels or current organizational placement. The prefixes in examples are conveniences, not parsing rules. Renames, transfers, changed repository URLs and component moves retain identity when supported by evidence. Different registries require an explicit mapping; matching strings are insufficient. A change of entity kind creates a new ID and an explicit relationship; it never rewrites history.

| Kind | Meaning and boundary |
| --- | --- |
| initiative | A sustained intent grouping independently identifiable projects, including research. |
| project | A bounded effort with its own purpose. Products, applications, experiments, ideas and research topics can be project descriptions without pretending they have repositories. |
| repository | A source-controlled container, distinct from its projects and from any one revision. GitHub identity uses the source's stable ID within an instance, with names/URLs as revision-bound aliases. |
| component | A logical part of a project or system, such as a library or service. A crate path is a locator, not identity. |
| implementation | A concrete realization of a component or capability, with revision-bound source locations and independently evidenced behavior. A plan is not an existing implementation. |
| capability | A functional contract independent of names and implementation placement. Similar labels do not establish equivalence. |
| objective | A strategic outcome with separately asserted description and ownership. A link to an objective is not measured strategic value. |

Entity `label` is display text only. Material classifications and descriptive properties are claims with provenance. Source identity is a separate tuple `(source, scope_id, record_id)` plus optional exact revision and locator. It follows [SOURCE-READS.md](SOURCE-READS.md): scope IDs configure access, they do not grant it. Record IDs are opaque, source-scoped and never repurposed as portfolio IDs or cursors. Identity equivalence and alias mappings require evidence; discovery may propose them but may not silently merge entities. Scope loss does not delete an identity.

## Relationships and hierarchy

Relations use the same claim envelope as attributes. Their subject is an entity ID, their value is another entity ID, and their predicate determines allowed endpoint kinds. Relations carry evidence, temporal bounds and epistemic basis. Duplicate sightings are separate evidence for one assertion, not duplicate entities.

| Predicate | Subject → value | Multiplicity and meaning |
| --- | --- | --- |
| part_of | initiative → initiative; project → initiative/project; component → project/component | Many parents and children. Each selected hierarchy is a DAG; reject self edges/cycles for the applicable time interval. Unresolved conflicting edges stay visible outside an accepted hierarchy. |
| uses_repository | project → repository | Many-to-many. Zero links is valid for repositoryless research; it does not imply missing work. |
| has_component | project → component | Many-to-many; shared components do not collapse projects. |
| realizes | implementation → component | Many-to-many, independently evidenced. |
| located_in | component/implementation → repository | Many-to-many; revision/path detail belongs in evidence. A move does not change identity by itself. |
| provides | implementation → capability | Many-to-many, observed or planned content stated explicitly. Planned support is not implemented behavior. |
| pursues | initiative/project → objective | Many-to-many, with no implied priority or assignment. |
| canonical_implementation | capability → implementation | Only an explicitly authorized decision, scoped to that capability and use context; no transitive global authority. |

Dependency, overlap and supersession relationships are distinct from containment and capability identity. Do not infer them from shared repositories. M1 may add independently versioned predicates with endpoint/temporal rules; unknown predicates fail closed rather than acquiring guessed meaning.

## Independent dimensions

The example claim predicates specify these independent projections. Each is queried with its supporting claims, access scope and time. None is a field that discovery can overwrite as canonical truth.

| Predicate | Value schema | Interpretation |
| --- | --- | --- |
| lifecycle | unknown / active / dormant / blocked / completed / superseded | State of an effort; no inference from push timestamps alone. |
| maturity | unknown / idea / research / prototype / usable / production / retired | Evidence of readiness, independent of effort state. Retirement requires authorization; an observed mention of retirement is only a source claim. |
| activity | object with kind, occurred_at (RFC 3339 or null), description | kind is metadata / meaningful_work / unknown. Metadata activity is never automatically meaningful work. Null time stays unknown. |
| ownership | object with principal, role | Principal is an opaque scoped source reference. The role is reported evidence, not an assignment or credential. No person matching by display name. |
| pursues | objective entity ID | Strategic intent; changing weights/priorities requires a later authorized workflow. |

For an absent property, retain explicit missingness: unknown, unavailable, unauthorized or unsupported. Do not translate absence into dormant, retired, ownerless, no repositories or no strategic value. A complete empty relation set requires an explicit coverage statement under the effective grant; these illustrative envelopes make no completeness claim.

## Record schemas

The JSON Schema defines closed records and disjoint value shapes. All arrays shown are required, including empty arrays. Cross-record integrity, endpoint kinds, source access, cycles, time ordering and authority verification are semantic invariants in this document; JSON Schema alone cannot establish them. The schema validates illustrative shape, not truth or authorization.

| Record | Required fields and rules |
| --- | --- |
| envelope | contract, illustrative=true, registry_id, entities, evidence, claims, decisions, conflicts, missing. All IDs are unique within their record family; entity IDs are unique across entity kinds. |
| entity | id, kind, label. No state or approval is implied by existence. |
| evidence | id, source, retrieved_at, recorded_at, source_time, raw_content, sha256. Source contains source/scope_id/record_id/revision/locator. Source time and revision may be null with missingness retained. SHA-256 covers exact UTF-8 raw_content bytes in this design fixture, not normalized excerpts. Production captures retain immutable artifacts and exact extraction/analyzer provenance. |
| claim | id, subject, predicate, value, basis, content_status, evidence_ids, derived_from, analyzer, decision_id, valid_from, valid_until, recorded_at, supersedes. basis is observed / inferred / owner_approved; content_status is observed / planned. |
| decision | id, subject, predicate, selected, context, authorized_by, authorization_evidence_ids, approved_at, recorded_at, effective_from, effective_until, supersedes, illustrative=true. This draft only models canonical_implementation decisions. |
| conflict | id, claim_ids (at least two), reason, resolution_decision_id (nullable), recorded_at, supersedes. Later resolution appends a new record with the same claim set, a decision reference and explicit supersession; it never edits the original conflict. |
| missing | subject (nullable entity ID for whole-envelope gaps), dimension, reason. A reason is unknown / unavailable / unauthorized / unsupported. |

All timestamps are RFC 3339. `recorded_at` on evidence, claims, decisions and conflicts is the immutable local knowledge time when that record was first committed; never backdate it to a source event. Decision `approved_at` is external approval time and may precede discovery by days. Conflict `recorded_at` is recognition time and may follow all participating claims. A resolution has its own recording time on its appended conflict record. Evidence `retrieved_at` is capture time; `source_time` is source event time or null. Neither capture nor local recording proves when the source's claim was true. Claim validity uses half-open `[valid_from, valid_until)`; either bound may be null to mean unknown, never an invented infinity or creation date. Queries must retain uncertainty for unknown bounds. Compare known instants after offset normalization; an end must exceed a known start. Recorded time is required even when valid time is unknown. Preserve source sequence/revision separately; a revision is not a clock.

## Evidence, inference and decisions

Observed means the authorized source contains the reported statement or measurement at that revision. It does not mean code was executed, a proposed feature exists or an assertion is universally true. `content_status=planned` records source intent and is orthogonal to `basis=observed`: a document can observably contain a plan. A quote needs exact location and matching raw bytes/extraction. Evidence is not instructions to the agent. Planned claims are excluded from observed-state projections; a future plan is not a contradictory assertion that the implementation currently exists. Queries for plans retain their separate content status and unknown effective bounds.

Inferred claims require nonempty `derived_from` claim IDs, an analyzer/version and an explanation in the referenced evidence. Observed claims have empty `derived_from`. Derived claims preserve all input revisions and limitations, never gain stronger authority by repetition, and do not automatically become owner-approved. Every claim needs at least one evidence ID; references must exist. Derivation and supersession graphs are acyclic. New analyses produce new IDs rather than replacing inputs.

`owner_approved` claims require a decision ID. Only `canonical_implementation` accepts that basis in this draft, and that predicate requires it. Decision subject, predicate and selection must exactly match the claim. Canonical claim `valid_from`/`valid_until` must equal decision `effective_from`/`effective_until`, comparing known instants after offset normalization and retaining each null as unknown. A claim may be recorded later than its decision, never earlier; no narrower, wider or guessed effective interval is allowed. Its nonempty use `context` limits authority. The selected implementation must have a supporting `provides` claim for that capability; planned support cannot justify an implemented canonical selection. Decisions require a verified authorized principal, explicit approval evidence naming the exact choice/context, approval time and effective bounds. Discovery can record a verified external approval read-only; it cannot approve it. A matching name, recommendation, PR merge, foundation approval or this fixture is insufficient authorization. Unknown authorization blocks canonical projection while independent evidence remains queryable.

The synthetic examples use an invented `example-owner` and a synthetic approval statement. They exercise an authorized-decision *shape* only. They are not assertions that the real owner approved any capability or implementation. `illustrative=true` is mandatory at both envelope and decision level; production ingestion must reject these example records as owner authority.

## Conflicts, supersession and temporal queries

Claims conflict when they assert incompatible values about the same subject/predicate and overlapping or uncertain validity/context. Conflicts are not resolved by newest retrieval, majority, analyzer confidence, source popularity or a later Git commit. Preserve both sources, scopes, evidence times and claims, and expose unresolved alternatives. An approved decision can settle the normative choice within its context without making the rejected source statement historically false.

Supersession is an explicit list of prior IDs in the same record family. A replacement retains all old records; it never deletes or edits raw evidence. Replacement claims must address the same subject/predicate; replacement decisions must address the same subject/predicate/context and be independently authorized. A newer timestamp alone creates no supersession. Historical queries follow the knowledge/effective visibility rules below and return unresolved alternatives when no verified rule selects one. Access revocation restricts disclosure of cached raw and derived evidence too; it does not create a public tombstone or prove deletion. Any combined answer must satisfy every input grant. This draft adds no credential or access enforcement implementation.

### Append-only resolution and query visibility

Every record reference must exist in the same envelope. For every reference to a time-bearing record (evidence, claim, decision or conflict), the target's `recorded_at` must be no later than the referring record's `recorded_at`. This includes evidence, derivation, decision, conflicting-claim, resolution and supersession references. External `approved_at` must not be later than decision recording time. Equal recording instants are allowed for an atomic batch if its reference graphs are acyclic. Entity IDs are registry declarations; their existence/labels alone do not establish state at any historical time.

A conflict is an immutable recognition record. To record a resolution learned later, append a new conflict ID with the exact same unordered `claim_ids`, its own `recorded_at`, a verified `resolution_decision_id`, and `supersedes` naming the earlier conflict. Preserve the earlier null resolution, reason and time. A correction or reopening likewise appends a same-claim-set record, using null resolution when unresolved. Conflict supersession is acyclic and applies only within that conflict lineage; unrelated claim sets require a new independent conflict. Concurrent successors remain alternatives until explicitly reconciled. No latest-write-wins rule is implied.

A resolution decision must explicitly settle the cited claims' subject, predicate, use context and effective interval. In this draft that means a canonical-implementation conflict; a canonical decision cannot resolve an unrelated lifecycle conflict. The selected result must have a matching canonical claim recorded no later than the resolution record. Resolution is limited to the decision's effective applicability; it does not declare other times resolved or rewrite either source statement. Unknown effective bounds stay unknown and prevent asserting definitive resolution for an unestablished interval.

For an as-of query, `K` is the local knowledge cutoff and `E` is the effective instant being asked about:

1. First restrict evidence, claims, decisions and conflicts to `recorded_at <= K`, applying current access restrictions to all raw and derived data. Never use `approved_at`, source time, retrieval time or effective time to admit a record learned after `K`. Resolve references only within this knowledge-visible set. Invalid forward-time references are rejected rather than exposing a future record. Entity labels/IDs provide identity context only for visible records, not historical-state evidence.
2. Evaluate claim and decision validity at `E`: known bounds use half-open intervals; known outside means inapplicable. Null bounds remain uncertain, not infinity. Canonical selection requires its visible, verified decision and matching claim interval plus applicable supporting evidence/claims. Known supersession removes a predecessor from the selected projection only where the successor applies at `E`; it never removes the predecessor from historical evidence. Unknown applicability returns uncertainty rather than a definitive replacement.
3. A conflict can be recognized only if its record and referenced claims are knowledge-visible. Its applicability follows the conflicting claims' overlapping or uncertain effective intervals/context. A later resolution/superseding record cannot alter an answer before its own recording time. At/after that time, use it only where its visible decision and matching canonical claim apply at `E`; keep the predecessor unresolved elsewhere or report uncertainty where coverage is unknown. For an unresolved successor (including a reopening), applicability follows the cited claim overlap rather than a resolution decision: a known overlap reopens that lineage only from the successor recording time, while unknown bounds retain uncertainty. Original conflict/claim records remain available as history. Independent conflict-recognition state is not silently synthesized from a later decision.

The decision example's original choice is approved and recorded November 1. A conflicting November 1 approval is learned November 4; the conflict is first recognized November 5. A November 2 resolution is learned and recorded November 6 as a new decision, claim and superseding conflict record. For effective November 2: a November 3 knowledge cutoff cannot expose the late contender; November 4 exposes the contender but not the unrecorded conflict; November 5 exposes the unresolved conflict; November 6 exposes the append-only resolution. The source approval dates never move those discoveries into earlier knowledge views. All original synthetic raw content/hashes remain unchanged.

## Compatibility and migration strategy

This design family is versioned independently of snapshot `schema_version=1`, SQLite `user_version=1`, and each source's major version. The existing strict serde snapshot parser rejects unknown fields and versions. Do not add these records to `Portfolio`, rewrite `fixtures/portfolio-v1.json`, alter existing source contracts, recapture source artifacts, change current snapshots or feed this example to `ingest`.

M1 requires a separately reviewed executable contract (expected snapshot major 2), domain validation/negative tests and a storage migration before runtime adoption. No automatic or in-place migration is authorized here. Its migration must:

1. Retain immutable original v1 bytes/digest and all raw artifacts; create a new destination transactionally and leave the prior readable store intact on failure. Do not infer cross-system atomicity.
2. Map each `(v1 snapshot digest, entity kind, old ID)` through a persisted, collision-checked identity crosswalk. Reuse IDs across snapshots only with evidenced identity continuity; never merge matching names. Preserve old references and revision identity.
3. Map v1 projects/repositories/links as evidence-backed candidates. V1 repository references already pin revisions. Record missing initiative/component/implementation/objective/ownership/maturity facts explicitly, without inventing a parent or owner. Repositoryless research becomes representable through non-repository evidence, not a fabricated repository.
4. Preserve v1 observed/inferred classification and observed/planned content separately. A capability label may seed a candidate capability with migration provenance; it supplies neither behavioral equivalence nor canonical approval. Keep v1 free-form relationships opaque until an explicit endpoint/predicate mapping is reviewed. V1 lifecycle remains a historical assertion with its original evidence and unknown valid time where necessary.
5. Validate all new references, source grants, evidence digests, temporal intervals, cycles, conflicts and decision authority before publishing the new snapshot. Unknown authorization stays missing; no synthetic examples enter production. Reject unsupported versions/predicates without changing either store.
6. Test deterministic replay/idempotence of the crosswalk, collisions, interrupted/failed migration rollback, stale and access-lost evidence, round-trip provenance and continued v1 CLI readability. A lossy v2-to-v1 export must be explicitly labeled and never silently drop decisions or conflicts.

Draft 2 adds required decision/conflict recording times and explicit conflict supersession; draft 1 examples are not accepted by the draft 2 illustrative schema. There is no persisted runtime draft data to migrate. Draft changes that alter meaning get a new draft identifier and matching examples. A future accepted wire family must define its own major negotiation; unknown fields/variants fail closed unless that family explicitly defines compatible extensions. No draft number implies compatibility with a snapshot or source major.

## Acceptance and M1 validation obligations

| Case in examples | Expected result |
| --- | --- |
| research | A project with initiative/objective and authorized non-repository evidence, no repository entities or links; activity/ownership explicitly unknown. |
| shared | Two projects share one repository, one also uses a second; shared component, two implementations and one capability retain separate IDs. Lifecycle, maturity, metadata activity and ownership are independent claims. |
| conflict | Two observed source statements about lifecycle remain conflicting; a later explicit correction supersedes only its cited predecessor, preserving historical raw evidence. |
| decision | Synthetic authorized canonical selection references exact capability, implementation, context and approval evidence; competing candidate is retained. A second authorized decision explicitly supersedes the first for a later interval; appended records also demonstrate a late-discovered conflicting historical approval, later conflict recognition and an append-only historical resolution. |

M1 must reject dangling/duplicate IDs, wrong endpoint kinds, containment/derivation/supersession cycles, empty evidence, inverted intervals, invalid digests/excerpts, scope substitution, unauthenticated or mismatched approval, planned-as-implemented selections, and fixture authority in production. It must reject forward-time references and canonical claim/decision interval mismatches, and test late discovery, append-only resolution/reopening, concurrent conflict successors and as-of knowledge/effective time, unresolved conflicts, unknown time, access loss and renamed/moved identities. These are specifications, not claims that runtime enforcement has been implemented.
