// The menu of the docs, in the order a new user needs them. Every guide in docs/ is either here or in HIDDEN: the
// build stops when one is in neither, so a new guide cannot be forgotten.
export const MENU = [
  {
    title: 'Start here',
    pages: [
      { file: 'docs/install.md', title: 'Install', about: 'Every system, updates, checksums and removal' },
      { file: 'docs/docker.md', title: 'Docker', about: 'The image, Docker Compose and what it keeps' },
      { file: 'docs/dashboard.md', title: 'The web page', about: 'Try speech, add services, and see use and cost' },
      { file: 'docs/commands.md', title: 'Commands', about: 'Everything speakmux does from a terminal' },
      { file: 'docs/troubleshooting.md', title: 'Troubleshooting', about: 'What a message means, and what to do' },
    ],
  },
  {
    title: 'Services',
    pages: [
      {
        file: 'docs/providers/local.md',
        title: 'This computer',
        about: 'Whisper, Parakeet, Omnilingual, Supertonic and Paradee, offline',
      },
      { file: 'docs/providers/deepgram.md', title: 'Deepgram', about: 'Both directions, and live' },
      { file: 'docs/providers/gemini.md', title: 'Gemini', about: 'Both directions, and live' },
      { file: 'docs/providers/gnani.md', title: 'Gnani', about: 'Both directions, and live' },
      { file: 'docs/providers/groq.md', title: 'Groq', about: 'Whisper and Orpheus' },
      { file: 'docs/providers/openai.md', title: 'OpenAI', about: 'Speech to text' },
      { file: 'docs/providers/sarvam.md', title: 'Sarvam', about: 'Saaras and Bulbul, not tried yet' },
      {
        file: 'docs/providers/openai_compatible.md',
        title: 'Your own server',
        about: 'Any server with OpenAI’s audio format',
      },
      {
        file: 'PROVIDERS.md',
        name: 'Provider status',
        title: 'What each one can do',
        about: 'The status of every capability',
      },
    ],
  },
  {
    title: 'Set it up your way',
    pages: [
      { file: 'docs/routing.md', title: 'Routes', about: 'What happens to a request when a service fails' },
      { file: 'docs/configuration.md', title: 'Configuration', about: 'Every section and field of config.toml' },
      { file: 'docs/proxies.md', title: 'Proxies', about: 'Reach services through an HTTP or SOCKS5 proxy' },
      { file: 'docs/pass-through.md', title: 'Pass-through', about: 'Call a service’s own API with a gateway key' },
      { file: 'docs/monitoring.md', title: 'Monitoring', about: 'Requests, errors and cost in your own tools' },
      { file: 'docs/telemetry.md', title: 'Usage counts', about: 'What a report would hold, and how to say yes or no' },
    ],
  },
  {
    title: 'AI agents',
    pages: [
      { file: 'docs/agents.md', title: 'Your AI agent', about: 'Let it install speakmux, then just ask it' },
      {
        file: 'skills/speakmux/SKILL.md',
        out: 'docs/skill.html',
        title: 'The speakmux skill',
        about: 'What your agent reads, word for word',
        note: 'This is the skill itself, written for an AI agent. To use it, start with <a href="agents.html">Your AI agent</a>.',
      },
    ],
  },
  {
    title: 'Build with it',
    pages: [{ file: 'docs/api.md', title: 'API', about: 'Every endpoint, with examples, headers and errors' }],
  },
  {
    title: 'Take part',
    pages: [
      { file: 'CONTRIBUTING.md', title: 'Contributing', about: 'Set up, checks and what we expect' },
      {
        file: 'docs/contributing/add-a-provider.md',
        title: 'Add a service',
        about: 'From the first file to the pull request',
      },
      { file: 'KNOWN_ISSUES.md', title: 'Known issues', about: 'What doesn’t work yet, and what a fix needs' },
      { file: 'CHANGELOG.md', title: 'Changelog', about: 'What changed in each version' },
    ],
  },
];

// Not in the menu: how the project was planned and decided. Links to them go to GitHub.
export const HIDDEN = [
  /^docs\/(adr|plans|research|frontend-design)\//,
  /^docs\/design\.md$/,
  /^docs\/contributing\/release\.md$/,
];
