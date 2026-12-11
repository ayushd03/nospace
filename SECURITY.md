# Security

nospace deletes files, so a bug that makes it delete the wrong thing is a security bug. So is anything that lets a rule file or the web UI reach outside the locations described in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#invariants).

## Reporting

Please report privately through GitHub: open the repository's **Security** tab and choose **Report a vulnerability**. Include the rule or steps involved and your operating system. You will get a reply within a few days.

Please do not open a public issue for something that can cause data loss.

## Scope

- Deleting or trashing a path that no rule reported
- A rule pattern that escapes the home folder or an allowed variable
- Following a symlink out of a reported location
- The menu bar or automatic cleaning touching anything outside the safe lane

Rules that are merely too aggressive (a `safe` target that should be `caution`) are ordinary bugs: open an issue.
