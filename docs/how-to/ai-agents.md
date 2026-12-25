# Setting up an AI agent

Ream can talk to AI agents such as Claude, Codex, Gemini, GitHub Copilot and others that speak the [Agent Client Protocol](https://agentclientprotocol.com). Nothing about AI runs until you install one.

## Install one

1. Open your project folder, then the robot button at the top right, or *Tools → AI Agents…*.
2. Choose *Get agents…* and install the one you want. Ream downloads it from the public list of the protocol and checks the download where the list gives a checksum.
3. Some agents are a package for Node. If your computer has no Node 22 or newer, Ream downloads its own copy for them; you do not need to install Node yourself. Ream's own Node keeps up with the security releases of its version: at each start, unless "Look for new versions" is off in the settings, Ream asks nodejs.org whether one came out, and if so installs the newest release of the same version in the background, checked with the SHA-256 that nodejs.org publishes. A Node of your own is left to you.
4. A few are a package for Python, marked "uses Python, through uv". Ream installs them with [uv](https://docs.astral.sh/uv/): yours if it is on your `PATH`, or else its own, which it downloads first. uv fetches a Python for the agent if your computer has none that fits. The packages come from PyPI, and uv checks them against the checksums that PyPI gives, as npm does for Node packages.

Agents you already installed yourself, such as `claude-agent-acp`, `codex-acp`, `gemini`, `copilot`, `cursor-agent`, `opencode` or `goose`, are found on your `PATH` and listed as well.

## Log in

Each agent belongs to a company or project and uses its own account; Ream never sees your password. The first time, the chat shows the ways the agent offers to log in, as buttons. If none of them works, open a terminal, start the agent's own program there (for example `claude`, `codex` or `gemini`), log in, and choose *Try again* in Ream. Whether it costs money, and how much, is between you and that company; some have a free plan.

## Let it work

- The agent sees the files of the open project. It can propose changes, which Ream shows as a comparison first, and you accept or reject them.
- *Accept edits* below the input lets it change ordinary project files without asking, for this project. Commands, hidden files such as those in `.git`, and files outside of the project still ask.
- It can build the document and check its own work through tools that Ream gives it: it can look at a finished page as a picture, read the text of the built PDF, or get a copy of the PDF to open with its own tools.
- To show it something, paste a screenshot into the input, or drag files onto the chat; they go along with your next message.
- The plus button starts another conversation beside the current one; the robot button starts one with another agent.

## When it does not work

- **"Could not log in"**: log in with the agent's own program in a terminal, as above.
- **An agent does not start**: remove it under *Tools → AI Agents…* and install it again. Agents that need Node fetch Ream's own Node again if it is missing; those in Python are installed again with uv.
- **Your own agent**: add it in the settings file, `ream/settings.json` in your configuration folder:

  ```json
  "agents": [{ "name": "My agent", "program": "/path/to/agent", "arguments": ["--acp"] }]
  ```

An agent is a program that runs with your rights on your computer. Install only agents you trust.
