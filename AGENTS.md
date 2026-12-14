# RedTick Launcher development

Use the repository lockfiles and the checks in [CONTRIBUTING.md](CONTRIBUTING.md). Keep tests in isolated, disposable directories. Never modify another launcher's files or read its credentials. Do not use shared writable game data.

- Keep provider access disabled until the project has the relevant approval. Never commit tokens, application secrets, personal files or game binaries.
- Preserve the separation between launch, installation and management targets. Confirm destructive actions and restore worlds as independent copies.
- Maintain English and Simplified Chinese UI labels, stable option values, keyboard navigation and both themes. Use the supplied classic Steve skin as the default preview. Do not add private player libraries or credentials.
- Document verification limits in [the test report](docs/TEST_REPORT.md). A source upload does not approve a binary release. Keep security reports private.
