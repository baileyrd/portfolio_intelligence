# Codex Project Kickoff — Portfolio Intelligence Platform

## Mission

Design and bootstrap a standalone, general-purpose, AI-native Portfolio Intelligence Platform that provides a unified understanding of projects, repositories, applications, capabilities, dependencies, investments, decisions, and development opportunities.

The platform must support management of an entire portfolio of professional, personal, research, and software-development initiatives, with software engineering as the initial priority.

**The central objective is to prevent duplicated effort, preserve project continuity, identify opportunities for reuse and consolidation, and intelligently recommend what to work on next.**

The platform must integrate tightly with the Rusty Mill ecosystem while remaining architecturally independent.

This is a new project. Do not assume a repository or Mill Board project already exists.

## 1. Problem Statement

The owner maintains approximately 300 GitHub repositories and numerous ongoing, dormant, experimental, and partially completed projects.

A recurring development pattern is:

1. A new idea generates intensive development activity.
2. Attention shifts to another idea or initiative.
3. The original project becomes dormant.
4. Weeks or months later, the original idea is revisited.
5. Existing implementations, decisions, and prior research are sometimes overlooked.
6. Functionality is unintentionally reimplemented.

Rusty Mill was created partly to address this problem. For example, several independent HTTP implementations existed across projects, creating unnecessary duplication.

Rusty Mill now consolidates reusable libraries, applications, and platforms into authoritative implementations. This consolidation remains ongoing.

The Portfolio Intelligence Platform must extend this visibility across the entire development portfolio, including repositories outside Rusty Mill.

It must answer questions such as:

- What projects and capabilities already exist?
- Have I built something similar before?
- Which implementations duplicate one another?
- Which implementation should become authoritative?
- Which projects are active, dormant, blocked, completed, or superseded?
- What was I trying to accomplish when I stopped working on a project?
- What decisions were previously made, and why?
- Which projects should be resumed, consolidated, archived, or retired?
- What is the highest-value next action across the portfolio?
- What new project ideas have emerged from prior conversations but were never formally established?

## 2. Architectural Position

The platform must be an independent intelligence and portfolio-management system, not another development orchestrator.

Preserve these responsibilities:

| System | Authority and responsibility |
|---|---|
| Portfolio Intelligence | Portfolio discovery, capability inventory, analysis, recommendations, strategic prioritization |
| Rusty Mill | Reusable implementations, canonical capabilities, applications, and platforms |
| Mill Board | Authoritative development cards, milestones, dependencies, and execution progress |
| Converge Continuum | Agent-native development coordination, change intelligence, integration, and recovery |
| Ledger | Durable evidence, claims, historical knowledge, and provenance where available |
| RemindMe | Existing persistent memories, discussions, decisions, and contextual recall |
| GitHub | Repository content, commits, pull requests, branches, and source history |
| ChatGPT Projects | Human-facing conversation and knowledge organization |

Do not recreate the functionality of these systems.

Integrate through explicit, versioned interfaces and adapters.

Treat existing systems as authoritative within their respective domains.

## 3. Core Platform Capabilities

### A. Portfolio Registry

Create a unified registry of initiatives, projects, repositories, products, applications, components, experiments, research topics, and ideas.

Support:

- Multiple repositories belonging to one project.
- Multiple projects sharing one repository.
- Projects without repositories.
- Projects spanning personal and professional domains.
- Parent/child project relationships.
- Project lifecycle and maturity.
- Ownership and strategic objectives.
- Historical milestones and decisions.
- Links to external systems.

Distinguish observed facts from inferred classifications and owner-approved decisions.

### B. Capability Intelligence Registry

Develop a capability model that describes what software actually does, independently of repository names or organizational boundaries.

Capabilities may include HTTP, databases, storage, networking, cryptography, messaging, agent coordination, scheduling, terminal interfaces, authentication, observability, and other functionality.

Identify:

- Equivalent implementations.
- Overlapping functionality.
- Complementary implementations.
- Reusable libraries and services.
- Canonical implementations.
- Superseded implementations.
- Missing capabilities.
- Opportunities for consolidation.

A capability can exist in multiple repositories, crates, applications, or platforms.

Do not assume similarly named implementations are functionally equivalent.

### C. Duplication and Consolidation Intelligence

Analyze implementations across repositories and identify potential duplication.

Use multiple forms of evidence:

- Source structure and interfaces.
- Dependency graphs.
- Functional behavior.
- Tests and documented contracts.
- Architectural documentation.
- Historical decisions.
- Performance measurements where comparable.

Generate evidence-backed recommendations to reuse, extend, consolidate, retain separately, or retire implementations.

Recommendations must explain their reasoning, confidence, tradeoffs, and possible functionality loss.

Never automatically delete or consolidate code.

### D. Project Continuity Intelligence

Preserve enough context to resume a project after weeks, months, or years.

For each project, provide:

- Original purpose and goals.
- Current implementation status.
- Last meaningful development activity.
- Previously completed work.
- Unfinished work.
- Known blockers.
- Important architectural decisions.
- Relevant discussions and documentation.
- Dependencies on other projects.
- Recommended next action.

Do not treat inactivity as proof of abandonment.

### E. Portfolio Prioritization

Provide transparent, configurable prioritization based on:

- Strategic value.
- Potential reuse.
- Project maturity.
- Remaining effort.
- Technical risk.
- Dependencies.
- Duplication reduction.
- Opportunity cost.
- Owner priorities.
- Confidence in available evidence.

Support what-if comparisons and explainable recommendations.

Avoid presenting speculative estimates as measured facts.

### F. Knowledge and Conversation Discovery

Design integration paths for ChatGPT conversations, ChatGPT Projects, RemindMe, Ledger, and other authorized knowledge sources.

Identify:

- Existing projects mentioned in discussions.
- Ideas that never became projects.
- Architectural decisions.
- Unresolved research.
- Requirements and enhancements.
- Repeated or overlapping proposals.

Maintain provenance to original discussions.

Do not assume complete ChatGPT conversation-history access or automatic ChatGPT Project creation/migration capabilities. Identify supported access methods and limitations.

### G. Portfolio Relationship Graph

Model relationships such as:

- Project implements capability.
- Repository belongs to project.
- Application depends on library.
- Implementation duplicates capability.
- Project supersedes project.
- Decision governs implementation.
- Discussion proposes project.
- Project depends on milestone.
- Capability has canonical implementation.

Support cross-project impact and dependency analysis.

## 4. AI-Native Design

AI agents should be first-class consumers of portfolio intelligence.

Expose read-only queries through a versioned API and, where appropriate, MCP.

Examples:

- `find_existing_capability`
- `find_similar_projects`
- `get_project_context`
- `identify_duplicates`
- `recommend_consolidation`
- `get_portfolio_priorities`
- `explain_project_relationships`
- `recommend_next_action`

Use structured, provenance-backed responses.

Keep inference and recommendations separate from authoritative records.

All changes to canonical project classifications, consolidation decisions, or retirement status require explicit authorization.

The initial system must operate in read-only discovery and recommendation mode.

## 5. Technology and Engineering Direction

Use Rust as the primary implementation language.

Favor:

- Small, modular components.
- Ports-and-adapters architecture.
- Explicit domain boundaries.
- SOLID, DRY, and KISS principles.
- Minimal external dependencies.
- Local-first execution.
- Deterministic core behavior.
- Testable interfaces.
- Versioned contracts.
- Incremental indexing.
- Recoverable processing.
- Resource-efficient operation.

Evaluate reuse of existing Rusty Mill crates before introducing new implementations.

Do not automatically import Rusty Mill's entire dependency graph into the standalone platform.

Prefer explicit adapters and narrowly scoped dependencies.

Do not introduce distributed infrastructure, cloud hosting, paid services, or heavyweight databases without demonstrated need.

## 6. Required Initial Discovery

Before implementing the platform, inspect available authoritative sources.

### Rusty Mill

Repository: `Rusty-Mill/rusty_mill`

Identify existing capabilities related to:

- Repository analysis.
- Dependency inspection.
- Code and semantic search.
- Knowledge representation.
- Graph analysis.
- Agent integration.
- MCP interfaces.
- Persistent storage.
- Scheduling and telemetry.
- Duplicate detection.

Identify reusable components and gaps.

### Mill Board

Inspect its current project and card registry.

Determine whether portfolio-level features already exist.

Do not create duplicate projects or cards.

### Converge Continuum

Inspect the approved architecture and implementation roadmap.

Define the boundary between portfolio intelligence and development orchestration.

### Ledger and RemindMe

Identify reusable knowledge, evidence, provenance, and historical-context interfaces.

Respect access controls and source authority.

### GitHub

Evaluate scalable repository discovery across approximately 300 repositories.

Consider pagination, incremental synchronization, API limits, private repositories, and analysis cost.

Do not clone every repository or perform exhaustive analysis during initial discovery.

## 7. Initial Implementation Roadmap

Propose a milestone-based roadmap with bounded, independently testable development slices.

Use this starting structure, adjusting it only when discovery provides evidence.

**M0 — Discovery and Architecture**

- Audit existing systems for reusable capabilities.
- Define platform boundaries.
- Establish the canonical portfolio domain model.
- Define integration contracts.
- Record initial architecture and development plan.

**M1 — Portfolio Registry**

- Bootstrap the Rust workspace.
- Implement local persistence.
- Register projects and repositories.
- Support provenance and lifecycle states.
- Build basic query interfaces.

**M2 — GitHub Portfolio Discovery**

- Implement authorized repository discovery.
- Ingest repository metadata.
- Detect development activity and dormancy.
- Support incremental refresh.
- Link repositories to projects.

**M3 — Capability Registry**

- Inventory reusable capabilities.
- Analyze Rust workspace and crate relationships.
- Identify possible implementation overlap.
- Establish canonical capability references.

**M4 — Knowledge and Continuity**

- Integrate available memory and knowledge sources.
- Reconstruct project context.
- Identify undocumented or dormant initiatives.
- Generate project-resumption summaries.

**M5 — Duplication and Consolidation Intelligence**

- Generate evidence-backed duplication candidates.
- Compare functionality and contracts.
- Identify canonical implementation candidates.
- Produce consolidation recommendations.

**M6 — Portfolio Prioritization**

- Implement transparent prioritization.
- Analyze dependencies and opportunity costs.
- Recommend high-value next actions.
- Support owner-controlled decision scenarios.

**M7 — Agent and User Interfaces**

- Expose read-only MCP/API capabilities.
- Provide an interactive portfolio workbench.
- Support project, capability, and relationship exploration.
- Integrate approved recommendations with Mill Board planning.

## 8. First Working Vertical Slice

Avoid spending the initial effort exclusively on documentation.

Deliver a small, working end-to-end demonstration that:

1. Registers a handful of known repositories.
2. Identifies their associated projects.
3. Records basic capabilities and relationships.
4. Detects at least one plausible overlap.
5. Produces an evidence-backed reuse or consolidation recommendation.
6. Shows the source evidence and confidence level.
7. Produces a concise project-resumption summary.

Use Rusty Mill and a small number of related repositories as the initial evaluation set.

Do not label an overlap as a verified duplicate without supporting evidence.

## 9. Deliverables

Produce:

1. **Existing Capability Assessment** — What can be reused and what must be built.
2. **Architecture Specification** — Boundaries, domain model, adapters, persistence, provenance, and security.
3. **Implementation Roadmap** — Milestones, dependencies, acceptance criteria, and measurable outcomes.
4. **Initial Rust Workspace** — A working, testable implementation foundation.
5. **Vertical-Slice Demonstration** — Evidence-backed project and capability discovery.
6. **Mill Board Proposal** — Project structure, milestones, child cards, and Codex-ready prompts.

If a repository or Mill Board project must be created, prepare the proposed names and configuration and request owner approval before creating them.

## 10. Execution Rules

- Treat existing repositories and Mill Board as authoritative.
- Do not change or consolidate existing implementations.
- Do not duplicate established platform responsibilities.
- Do not create speculative infrastructure.
- Do not modify unrelated repositories.
- Do not silently invent project classifications or architectural decisions.
- Prefer working implementation over governance-only work.
- Keep documentation alongside corresponding code.
- Report measured facts separately from hypotheses.
- Do not self-approve or self-merge pull requests.
- Preserve independent review and CI requirements.

## 11. First Response Required

Before beginning implementation, report:

1. Which existing systems and capabilities were inspected.
2. Which reusable components were identified.
3. Whether any existing project substantially overlaps this proposed platform.
4. Recommended initial architecture and repository structure.
5. Proposed project name.
6. The smallest viable implementation slice.
7. Any decisions requiring owner approval.

Proceed with authorized read-only discovery and architecture work. Do not create the repository, register a new Mill Board project, or modify existing projects until the owner approves the proposed foundation.

**Guiding principle: Know what already exists before building something new.**