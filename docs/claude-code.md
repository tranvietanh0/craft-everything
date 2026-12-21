# Using Claude Code as the builder

Craft Anything can build with the person's own local Claude Code. This page records what the
integration does, why it is shaped this way, and what remains to confirm.

## How it works

- Craft Anything finds the `claude` program on the computer (PATH or `~/.local/bin`) and runs it
  as a child process in headless mode, as documented by Anthropic: `claude -p <task>
  --output-format stream-json --verbose`, with `--resume <session>` to continue a project.
- The working folder is the project folder. Craft Anything's own tools are offered through
  `--mcp-config` (our MCP server, `craft-anything-cli mcp --project … --inbox …`) with
  `--strict-mcp-config`. A build checks that `craft-anything-cli` starts before doing anything
  else, and says so plainly if not. Without the server Claude Code stops at its first approval
  with `MCP tool mcp__craft-anything__core_action_approve … not found. Available MCP tools: none`,
  and its MCP log blames an executable called `stdio`: that's Claude Code's wording for a command
  that wouldn't start, whatever the command was, not something in our config.
- Our MCP server runs in the build's mode (`--deep` or `--clean-room`); in Deep mode it lists
  every tool (`--all-tools`).
- Permissions: read-only tools (`Read`, `Glob`, `Grep`) and our MCP tools are pre-allowed in Deep
  mode. In Clean room only `TodoWrite` is: reads go through the approval tool too, which refuses
  anything in the original's folder or on its site (the project folder excepted).
  A Deep builder may start subagents (`Agent`): they get only the builder's tools and the
  session's permissions, and starting one is an "other tools" action for the approval tool.
  Clean room leaves `Agent` out (#1105).
  Every other action (writing files, running commands, fetching the web) goes through
  `--permission-prompt-tool mcp__craft-anything__core_action_approve`. That tool allows edits
  inside the project's `app/` folder and a fixed list of build commands (`npm install`,
  `npm run build`, `cargo build`…), refuses dev servers (they never exit), and decides the rest
  by its kind (the web, commands, files outside the project, pushing and publishing, deletes
  outside the project, system changes, other tools): each project can choose allow, ask or
  refuse per kind (`project_approvals_set`), and an unchosen kind follows Auto mode. Asking shows
  a card in the app ("Allow once / Always for this project / Don't allow"); "Always" on a push,
  delete or system change allows that whole kind for the project. A builder's own call to
  `project_approvals_set` can only make a kind stricter, also through `craft-anything-cli` run
  from its shell (agents we start have `CRAFT_ANYTHING_AGENT` set), and a command that names
  `craft.json`, the inbox, the approvals tool or that variable counts as a system change. These
  raise the bar; they aren't a wall: a builder allowed to run any command runs with the person's
  own permissions and could change those files another way, so "commands: allow" (Auto mode's
  default) trusts the builder.
- Questions: Claude Code's own question tool is disabled for these runs (`--disallowedTools
  AskUserQuestion`); the agent uses our `core_person_ask` tool, which shows a card with buttons.
- Before a build starts, `claude auth status` is checked. If Claude Code isn't signed in, the run
  stops with: "Sign in to Claude Code: open a terminal and run `claude auth login`".

## Using your own Claude Code skills

`craft-anything-cli rebuild … --deep --user-skills` lets a Deep Claude Code builder use the
person's own Claude Code setup:

- the `Skill` tool is added to the builder's tools (`Agent` stays), so skills in `~/.claude/skills`
  can run, including ones that run as a forked subagent;
- `--strict-mcp-config` is left out, so the person's own MCP servers load beside ours (our
  `--mcp-config` is still passed);
- the builder's preamble says the skills are there, an Android package (`.apk`, `.xapk`,
  `.apks`, `.aab`) target should use the person's APK-port skill if one is listed, and each
  finished feature gets a `tests/<feature>.md` (Goal, Setup, Steps, Expected, Not done yet) for
  human testers.

Starting a skill goes through the approval tool as its own kind, `skills` (Auto mode allows it,
otherwise the person is asked; "Always" allows the kind, and `project_approvals_set` can refuse
it). Whatever the skill then does goes through the approval tool like any other action of the
builder, and so does a call to one of the person's own MCP servers (an "other tools" action).

The trade-off: the person's own hooks, skills and MCP servers run with the person's own
permissions. Craft Anything's approvals cover what the builder asks Claude Code to do, but not
what a hook or an MCP server does on its own. That is why it is off by default and a run asks
for it each time (it is never saved with the backend).

It needs Deep mode: a skill can read anything, which Clean room's approval tool can't keep out of
the original, so Clean room never gets `Skill` and the run stops with a message saying so. Other
builders have no such skills, so asking for it with one is refused the same way, not ignored.

## Claude Code in herdr

The backend **Claude Code (herdr)** (agent id `claude-code-herdr`) runs the person's own,
interactive Claude Code in a pane of [herdr](https://herdr.dev), a terminal workspace manager for
coding agents, instead of `claude -p`. Every message of it goes there: builds, chats and questions
about a build. The person can watch each run, and Claude Code uses their own sign-in, settings,
skills, hooks and rules.

How a conversation runs:

- The project's workspace in herdr is labelled `craft <project folder>`; it is made on first use
  (`herdr workspace create --cwd … --no-focus`) and reused afterwards. Each conversation opens a
  pane of its own beside the workspace's first pane (`herdr pane split`), with the same limits and
  effort a headless run gets set in its environment, and starts Claude Code in it as
  `craft-<folder>-<b|q|c><hash>` (`herdr agent start … --kind claude`).
- Claude Code gets the headless adapter's arguments without what only a headless run has: no
  `-p`, `--output-format`, `--verbose` or `--permission-prompt-tool`. The tool lists
  (`--tools`, `--allowedTools`, `--disallowedTools`), our MCP server (`--mcp-config`,
  `--strict-mcp-config`), `--model` and `--resume` are the same. The preamble and the MCP config
  are written to files (`--append-system-prompt-file`, `--mcp-config <file>`), so nothing long or
  quoted is typed into the pane's shell. A new session is named with `--session-id`.
- Each message is typed with `herdr agent prompt` (herdr pastes it as one submission). A message
  over 20,000 characters goes in a file and the prompt says where to read it.
- Progress comes from Claude Code's transcript, `<home>/.claude/projects/<folder>/<session>.jsonl`
  (`<folder>` is the working folder with every character that isn't a letter or digit replaced by
  `-`). Its entries are read by the headless adapter's own parser, so text, tool calls, the
  `feature` events and errors come out as before. Usage is added up per model message and priced
  at list prices (an estimate). A turn is over when the transcript records its end
  (`turn_duration`) and herdr reports Claude Code idle again.
- Stopping a turn presses Escape in the pane. When the conversation ends (the build finishes or
  the app closes) Claude Code is ended with `/exit`, which frees its name; the pane and the
  workspace stay open so the person can look at what happened. A later run closes panes of
  earlier runs in the same folder that nothing runs in any more.
- When Craft Anything runs in WSL and herdr on Windows, paths are mapped (`/mnt/c/x` is `C:\x`,
  other paths are `\\wsl.localhost\<distro>\…`), and our MCP server is started from Windows as
  `wsl.exe -d <distro> --exec <craft-anything-cli> mcp …` (`--exec`, so no shell reads the paths
  again). Claude Code's folder is the Windows profile's `.claude` (asked of `cmd.exe` once).
- herdr is found from the backend's program setting, else `CRAFT_HERDR`, else `herdr` on PATH,
  else the newest `~/.herdr/packages/standalone/releases/*/herdr(.exe)` in the home folder herdr
  runs under. It is offered as a backend when herdr is installed. When `herdr status server --json`
  says its server isn't running, a build starts it (`herdr server`, without a window), and herdr
  keeps it after Craft Anything exits; run `herdr` to look at its workspaces.

What is different from the headless adapter:

- **Approvals are the person's, in the pane.** Our approval tool isn't used, so Craft Anything's
  per-project approval choices and Auto mode don't apply; Claude Code's own permission rules and
  mode (from the person's settings) do. When Claude Code waits for an answer, herdr reports it as
  blocked and the run says "Waiting for approval in herdr: …". Questions still come to us
  (`AskUserQuestion` stays refused; the builder uses `core_person_ask`).
- **Clean room can't build here.** A Clean room builder needs every read checked by our approval
  tool; in the pane one click could allow reading the original. Such a run stops with a message
  instead. Clean room chats and questions are allowed: their file tools are refused with
  `--disallowedTools`, which no answer in the pane can override.
- The notes hook isn't passed: from Windows it would have to reach a WSL path through a shell. A
  note added during a build reaches the builder at its next message.
- A question forks the builder's session as before; its copy can't be left unwritten
  (`--no-session-persistence` would leave no transcript to read), so it is deleted when the
  question is answered.

### Trusting the project folder (once)

Claude Code asks "Do you trust this folder?" the first time it starts in a folder. Craft Anything
never answers that for the person: herdr reports the dialog as blocked, the dialog is closed with
"No" (Escape) and the run stops with "Claude Code is asking to trust <folder> in herdr". Seen
live with Claude Code 2.1.332: herdr's `agent start` reports it ready first and the dialog comes
right after, so the first moments after a start are watched for it.

To do it once: open a terminal (or the herdr pane) in the folder, run `claude`, choose "Yes, I
trust this folder", then `/exit`. Trusting a folder above also covers the folders inside it: Claude
Code 2.1.332's own check walks up the parent folders and stops at the root of the git repository
the folder is in. So a folder like `C:\Projects\ports` trusted once covers every port
under it, except a port that is a git repository of its own (the Discord bot's ports are, when
`GITHUB_OWNER` is set): those need their own folder trusted. (Read from Claude Code's program, not
tried live: trusting a folder is the person's step.)

The person can also record that answer with the `project_folder_trust` tool (the CLI, MCP and the
app's agent all call it). It trusts the open project's folder, or its workspace folder (where a
rebuild's builder runs) when `folder` names it; any other folder is refused. It writes
`projects["<folder>"].hasTrustDialogAccepted = true` into Claude Code's global `.claude.json`
(`CLAUDE_CONFIG_JSON` when set, else the home folder's), in the path form Claude Code keys it by:
`C:/…` with forward slashes on Windows. Only that key changes; the file is replaced atomically.
Trusting a folder lets its own Claude Code settings and hooks run, so the tool needs consent.
The writer is `craft_anything_ai::cli_agents::herdr::trust`, shared with the Discord bot.

The Discord bot can record that answer for the port folders it makes itself, opt-in with
`PRETRUST_PORTS=1`: it sets the same key before a herdr build, for nothing outside its
`PORTS_ROOT`. The adapter still never answers the dialog. Details, the trade-off and the race with
Claude Code writing the same file: [docs/discord-bot.md](discord-bot.md#trusting-port-folders-for-you).

### What was checked live, and what wasn't

Checked live (herdr 0.9.3 and Claude Code 2.1.332 on Windows, Craft Anything in WSL, a chat in a
new folder): the workspace and pane were made, Claude Code was started with the mapped paths
(`\\wsl.localhost\<distro>\tmp\…\preamble.md`, `…\mcp.json`), `--tools=` and `--session-id`
arrived as single words, the trust dialog was seen, closed with "No" and reported, and nothing was
left running. herdr starts `claude.exe` with PowerShell's `Start-Process -ArgumentList` and the
arguments joined by spaces, so an argument with a space in it would be split: such a run is
refused with a message naming the argument.

Not checked live yet, because that folder wasn't trusted (trusting it is the person's step): the
transcript being read during a real turn, the turn's end, `--resume` of a saved session,
questions, and our MCP server started from Windows through `wsl.exe`. The tests cover the
arguments, the paths, the transcript reading and the turn's handling of herdr with a stand-in.

## Chats and questions in Clean room

Outside a build there is no approval tool, so Clean room's rule that nothing inside the original is
read can't rest on it. It isn't left to Claude Code's defaults either (they let it read in its own
folder, and a release or an allow rule added later could change them) (#564):

- A **chat** in Clean room starts Claude Code with `--disallowedTools` naming its own file tools
  (`Read`, `Glob`, `Grep`, `LS`, `NotebookRead`) and its changing and web tools. A deny rule beats
  any allow, so it works only through our tool server, which keeps the original out of reach
  (`clean_room.rs`). In Deep mode a chat is unchanged.
- A **question** about a build in Clean room refuses the same file tools (it already offered none).
- A chat over **ACP** in Clean room refuses the agent's own read, write, command and fetch
  requests instead of showing them as a card the person could allow with one click; its other
  requests (planning, our tools) are allowed.
- Other agents (Codex, Gemini CLI, OpenCode, Antigravity, Hermes, Maki) are not held to this in a
  chat: they keep whatever sandbox they have, if any. See the roadmap's R2.2.

Not yet checked live against Claude Code or an ACP agent (the tests cover the flags and the
approver).

## Under Flatpak

The Flatpak build can read the home folder but not write to it, so Claude Code can't save its
conversations in `~/.claude`: the first turn ran, and `--resume` then said "No conversation found
with session ID" (#506). When the app runs in a Flatpak and `CLAUDE_CONFIG_DIR` isn't set, it starts
Claude Code with `CLAUDE_CONFIG_DIR` pointing at `craft-anything/claude` in the app's own data
folder (`~/.var/app/ai.storyteller.craft-anything/data/`), which is writable. Two consequences:

- Claude Code there is signed in separately from the one on the host. The sign-in message gives the
  command that does it through the sandbox:
  `flatpak run --command=sh ai.storyteller.craft-anything -c 'CLAUDE_CONFIG_DIR="$XDG_DATA_HOME/craft-anything/claude" "$HOME/.local/bin/claude" auth login'`
  (Craft Anything never reads Claude Code's credentials, so they aren't copied over.)
- Setting `CLAUDE_CONFIG_DIR` yourself, for example with `flatpak override --user --env=…`, wins.
  Builds on another computer over SSH are not changed.

Not yet checked in a real Flatpak (the tests cover the choice of folder and the message).

## Why this is within Anthropic's terms (as published, October 2026)

From Claude Code's *Legal and compliance* page:

- Third-party developers may not offer Claude.ai login in their own apps, route requests through
  Free/Pro/Max credentials on users' behalf, or collect, store or intermediate Claude.ai
  credentials or session tokens. Sign-in must complete through Anthropic's own flow.
- This "does not … prevent an end user from signing in to the unmodified Claude Code binary with
  their own Claude subscription".
- Products that run Claude Code must not modify the binary or disable its authentication
  methods, and may not pay for, resell or intermediate Claude usage.

Craft Anything:

- runs the unmodified `claude` binary that the person installed;
- never reads, stores or forwards credentials or tokens, and offers no Claude login of its own
  (sign-in happens in Claude Code: `claude auth login`);
- doesn't pay for, resell or meter Claude usage — usage is billed to the person under their own
  agreement;
- uses only documented flags (headless mode, MCP config, permission-prompt tool);
- describes it in plain text ("Builds with Claude Code") and doesn't use Anthropic's logos or
  the Claude Code name as a product or feature name.

## Whose account and terms

Craft Anything is open source and runs on the person's own computer. Whoever runs it runs their
own Claude Code, signed in to their own account, so their use falls under their agreement with
Anthropic, as with any other script that calls `claude -p`. The free release ships on that basis.
The questions below matter for a paid offering, where we would be the party.

## Open questions (need confirmation before a paid offering)

1. The Agent SDK overview says third-party developers may not "offer claude.ai login or rate
   limits for their products, including agents built on the Claude Agent SDK" without approval.
   Craft Anything doesn't offer a login, but it does let a person's subscription do work that
   our app orchestrates. The legal page explicitly allows end users to use their own
   subscription with the unmodified binary, which is what we do. Still, **confirm with Anthropic
   (sales/partnerships) that orchestrating the user's own CLI this way is acceptable at scale**,
   especially for the planned managed-subscription tier.
2. "Advertised usage limits for Pro and Max plans assume ordinary, individual usage." Rebuild
   rounds are bounded (default: first build + up to 6 refinements in the app, 2 in the CLI; `--rounds` changes it) to keep
   usage ordinary.
3. The managed tier (we pay for model access) must use the Claude API with our own key under
   the Commercial Terms, never users' subscriptions.

## The compliant alternative

If the subscription route is ever unsuitable, the same workflow runs with API-key backends:
Settings → AI → Anthropic (Claude API) or OpenRouter. Today those backends answer questions and
analyse targets; building with them needs a file-writing tool loop in our own agent (see
docs/STATUS.md, "Next").
