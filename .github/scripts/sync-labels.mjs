import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';

const labels = JSON.parse(readFileSync(new URL('../labels.json', import.meta.url), 'utf8'));
const repoIndex = process.argv.indexOf('--repo');
const repo = repoIndex > -1 ? process.argv[repoIndex + 1] : process.env.GITHUB_REPOSITORY;

for (const label of labels) {
  const args = [
    'label',
    'create',
    label.name,
    '--color',
    label.color,
    '--description',
    label.description,
    '--force',
  ];
  if (repo) args.push('--repo', repo);
  console.log(`Syncing label: ${label.name}`);
  execFileSync('gh', args, { stdio: 'inherit' });
}
