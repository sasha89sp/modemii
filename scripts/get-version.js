#!/usr/bin/env node
/**
 * scripts/get-version.js
 * Единый источник версии: читает версию из src-tauri/tauri.conf.json
 * и формирует сквозной номер сборки и тег v{версия}.{номер_сборки}.
 */

import fs from 'fs';
import path from 'path';
import { fileURLToPath } from 'url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);

const configPath = path.resolve(__dirname, '../src-tauri/tauri.conf.json');

if (!fs.existsSync(configPath)) {
  console.error(`::error::Config file not found: ${configPath}`);
  process.exit(1);
}

try {
  const content = fs.readFileSync(configPath, 'utf8');
  const config = JSON.parse(content);
  const version = config.version || '1.0.0';

  // Номер сборки из окружения CI (github.run_number) или по умолчанию 1
  const buildNumber = (
    process.env.BUILD_NUMBER ||
    process.env.GITHUB_RUN_NUMBER ||
    '1'
  ).trim();

  // Если запуск по тегу v* (например v1.5.3), сохраняем чистый тег или добавляем номер
  const gitRef = process.env.GITHUB_REF || '';
  let releaseTag = `v${version}.${buildNumber}`;
  if (gitRef.startsWith('refs/tags/v')) {
    releaseTag = gitRef.replace('refs/tags/', '');
  }

  const releaseName = `Huawei E173 Studio v${version} (Build ${buildNumber})`;

  const format = (process.argv[2] || 'json').toLowerCase();

  switch (format) {
    case 'version':
      process.stdout.write(version);
      break;
    case 'build_number':
      process.stdout.write(buildNumber);
      break;
    case 'tag':
      process.stdout.write(releaseTag);
      break;
    case 'name':
      process.stdout.write(releaseName);
      break;
    case 'github_output':
    case 'env': {
      const lines = [
        `version=${version}`,
        `build_number=${buildNumber}`,
        `release_tag=${releaseTag}`,
        `release_name=${releaseName}`
      ];
      const output = lines.join('\n') + '\n';
      if (process.env.GITHUB_OUTPUT) {
        fs.appendFileSync(process.env.GITHUB_OUTPUT, output, 'utf8');
      }
      process.stdout.write(output);
      break;
    }
    default:
      console.log(
        JSON.stringify(
          {
            version,
            build_number: buildNumber,
            release_tag: releaseTag,
            release_name: releaseName
          },
          null,
          2
        )
      );
  }
} catch (err) {
  console.error(`::error::Failed to parse version: ${err.message}`);
  process.exit(1);
}
