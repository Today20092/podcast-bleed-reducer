export const site = {
  name: 'CleanSlate',
  tagline: 'Offline microphone bleed reduction for multitrack podcasts.',
  description:
    'CleanSlate is a free, open-source desktop app that learns who is speaking on each microphone and turns down the bleed from everyone else. It runs offline on Windows, macOS and Linux.',
  repo: 'Today20092/podcast-bleed-reducer',
  repoUrl: 'https://github.com/Today20092/podcast-bleed-reducer',
  demoUrl: 'https://youtu.be/Tumeje13o5g',
  koFiUrl: 'https://ko-fi.com/ayoubab1',
  sponsorsUrl: 'https://github.com/sponsors/Today20092',
  issuesUrl: 'https://github.com/Today20092/podcast-bleed-reducer/issues/new/choose',
};

export const docs = (path: string) => `${site.repoUrl}/blob/main/${path}`;

export const navigation = [
  { label: 'How it works', href: '#how-it-works' },
  { label: 'Download', href: '#download' },
  { label: "What's new", href: '#whats-new' },
];
