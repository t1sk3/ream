# Using Git and GitHub

*View → Versions with Git* (Ctrl+Alt+G) shows what changed since the last commit, and commits, pushes and pulls. Rustex uses the Git that is installed on your computer, with your own keys and settings. Install Git first if you do not have it: it comes with macOS's command line tools, with Git for Windows, and with every Linux.

Rustex cannot type a password for Git. So when you push to GitHub, GitLab or another server for the first time, Git must already know how to sign in. Do one of these once:

- **GitHub's own program**: install the [GitHub CLI](https://cli.github.com) and run `gh auth login` in a terminal. It sets up Git to sign in to GitHub.
- **Windows**: Git for Windows includes Git Credential Manager. Push once in a terminal (`git push`), sign in in the window that opens, and Rustex can push from then on.
- **macOS**: push once in a terminal and sign in; the keychain remembers it.
- **An SSH key**: create one with `ssh-keygen`, add the public key to your account on the server, and use the `git@github.com:…` address of the repository. A key with a passphrase needs an SSH agent that knows it.

If pushing fails with *"Git needs to sign in there"*, one of these is missing.

## Tips

- *File → History…* keeps versions without Git, if you do not need a server.
- The `.rustex` folder holds comments and history. Commit it if the others should get the comments; leave out `.rustex/history` if the repository should stay small.
