import { useEffect, useState } from 'react';
import { activityLogger } from '../api/activityLogger';
import { listenUpdateProgress, tauriBridge } from '../api/tauriBridge';
import type {
  AboutBundlePayload,
  AppUpdateCheckResult,
  UpdateProgressEvent,
} from '../types/models';

interface AboutUpdateCardProps {
  version: string;
  changelogMd: string;
  autoCheckOnMount?: boolean;
  onQuickUpdateRc?: () => void;
  onNotify: (msg: string, variant?: 'cyan' | 'emerald' | 'amber' | 'rose') => void;
}

function formatMb(bytes: number | null): string {
  if (!bytes || bytes <= 0) return '—';
  return `${(bytes / (1024 * 1024)).toFixed(2)} МБ`;
}

export function AboutUpdateCard({
  version,
  changelogMd,
  autoCheckOnMount = false,
  onQuickUpdateRc,
  onNotify,
}: AboutUpdateCardProps) {
  const [bundle, setBundle] = useState<AboutBundlePayload | null>(null);
  const [includeRc, setIncludeRc] = useState(false);
  const [checking, setChecking] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [checkResult, setCheckResult] = useState<AppUpdateCheckResult | null>(null);
  const [progress, setProgress] = useState<UpdateProgressEvent | null>(null);
  const [showLicenses, setShowLicenses] = useState(false);

  useEffect(() => {
    let active = true;
    void tauriBridge
      .getAboutBundle()
      .then((res) => {
        if (active) setBundle(res);
      })
      .catch((err) => {
        const msg = err instanceof Error ? err.message : String(err);
        activityLogger.log('WARN', 'Updater', `Не удалось загрузить сведения о программе: ${msg}`, {
          errorCode: 'ABOUT_BUNDLE_ERR',
        });
      });

    let unlisten = () => {};
    void listenUpdateProgress((ev) => {
      if (active) setProgress(ev);
    }).then((fn) => {
      unlisten = fn;
    });

    if (autoCheckOnMount) {
      void tauriBridge
        .checkAppUpdate('sasha89sp/modemii', false)
        .then((res) => {
          if (!active) return;
          setCheckResult(res);
          if (res.updateAvailable) {
            onNotify(res.message, 'emerald');
          }
        })
        .catch((err) => {
          const msg = err instanceof Error ? err.message : String(err);
          activityLogger.log('WARN', 'Updater', `Фоновая проверка обновлений не удалась: ${msg}`, {
            errorCode: 'UPDATE_AUTOCHECK_ERR',
          });
        });
    }

    return () => {
      active = false;
      unlisten();
    };
  }, [autoCheckOnMount, onNotify]);

  const effectiveVersion = bundle?.version ?? version;
  const effectiveBuild = bundle?.buildNumber ?? 0;
  const effectiveChangelog = bundle?.changelogMd ?? changelogMd;
  const repoSlug = bundle?.repo ?? 'sasha89sp/modemii';

  const handleCheckUpdates = async () => {
    setChecking(true);
    try {
      const res = await tauriBridge.checkAppUpdate(repoSlug, includeRc);
      setCheckResult(res);
      onNotify(res.message, res.updateAvailable ? 'emerald' : 'cyan');
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      onNotify(`Ошибка проверки: ${msg}`, 'rose');
    } finally {
      setChecking(false);
    }
  };

  const handleDownloadAndInstall = async () => {
    if (!checkResult?.assetUrl || !checkResult.assetName) return;
    setInstalling(true);
    setProgress({
      stage: 'checking',
      progressPct: 2,
      downloadedMb: 0,
      totalMb: 0,
      message: 'Инициализация загрузки обновления...',
    });
    try {
      const msg = await tauriBridge.downloadAndInstallAppUpdate(
        checkResult.assetUrl,
        checkResult.assetName,
        checkResult.checksumsUrl,
        (ev) => setProgress(ev),
      );
      onNotify(msg, 'emerald');
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setProgress({
        stage: 'error',
        progressPct: 0,
        downloadedMb: 0,
        totalMb: 0,
        message: msg,
      });
      onNotify(msg, 'rose');
    } finally {
      setInstalling(false);
    }
  };

  const handleOpenFolder = async () => {
    try {
      const dir = await tauriBridge.openUpdatesFolder();
      onNotify(`Папка обновлений: ${dir}`, 'cyan');
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      onNotify(msg, 'rose');
    }
  };

  return (
    <div className="card">
      <div className="card-hdr">
        <span className="card-title">7. О программе, обновления GitHub и CHANGELOG.md</span>
        <div className="row wrap" style={{ gap: 6 }}>
          <span className="pill pill-cyan mono">
            v{effectiveVersion}
            {effectiveBuild > 0 ? ` · #${effectiveBuild}` : ''}
          </span>
          <button
            className="btn btn-xs"
            onClick={() => void handleOpenFolder()}
            disabled={installing}
          >
            Папка обновлений
          </button>
        </div>
      </div>

      <div className="card-body flush">
        <table className="prop-table">
          <tbody>
            <tr>
              <td className="p-label">Сборка</td>
              <td className="p-ctrl mono">
                Huawei E173 Studio v{effectiveVersion}
                {effectiveBuild > 0 ? ` (сборка #${effectiveBuild})` : ' (локальная сборка)'} ·{' '}
                {bundle?.platform ?? 'portable'} ({bundle?.arch ?? 'x86_64'})
              </td>
            </tr>
            <tr>
              <td className="p-label">
                Канал обновлений GitHub Releases
                <span className="p-hint mono">
                  {repoSlug} · Atom + SOCKS5h (10808/10809) откат
                </span>
              </td>
              <td className="p-ctrl">
                <div className="ctrl-box wrap" style={{ gap: 6 }}>
                  <div className="seg-group" style={{ width: 'min(184px, 100%)', flexShrink: 0 }}>
                    <button
                      className={`seg-btn ${!includeRc ? 'active' : ''}`}
                      onClick={() => setIncludeRc(false)}
                      disabled={checking || installing}
                    >
                      Стабильные
                    </button>
                    <button
                      className={`seg-btn ${includeRc ? 'active' : ''}`}
                      onClick={() => setIncludeRc(true)}
                      disabled={checking || installing}
                    >
                      RC / Тест
                    </button>
                  </div>
                  <button
                    className="btn btn-xs btn-primary"
                    onClick={() => void handleCheckUpdates()}
                    disabled={checking || installing}
                  >
                    {checking ? 'Проверка...' : 'Проверить'}
                  </button>
                  {onQuickUpdateRc && (
                    <button
                      className="btn btn-xs"
                      onClick={onQuickUpdateRc}
                      disabled={checking || installing}
                      title="Автоматически проверить, скачать (SHA-256) и установить последнюю тестовую (RC) версию"
                    >
                      ↓ Обновить RC
                    </button>
                  )}
                </div>
              </td>
            </tr>
          </tbody>
        </table>

        {checkResult && (
          <div
            className="well"
            style={{
              margin: '10px 12px 0',
              padding: 10,
              display: 'flex',
              flexDirection: 'column',
              gap: 8,
            }}
          >
            <div className="row-between wrap">
              <div className="row wrap" style={{ gap: 6 }}>
                <span
                  className={`pill mono ${
                    checkResult.updateAvailable ? 'pill-emerald' : 'pill-cyan'
                  }`}
                >
                  {checkResult.updateAvailable
                    ? `Новая: ${checkResult.latestTag}`
                    : `Актуальна: ${checkResult.latestTag}`}
                </span>
                {checkResult.isPrerelease && (
                  <span className="pill pill-amber mono">RC / Pre-release</span>
                )}
                <span className="card-sub mono">
                  Источник: {checkResult.source}
                  {checkResult.assetSize ? ` · ${formatMb(checkResult.assetSize)}` : ''}
                </span>
              </div>
              <div className="row wrap" style={{ gap: 6 }}>
                {checkResult.updateAvailable && checkResult.assetUrl && checkResult.assetName ? (
                  <button
                    className="btn btn-xs btn-primary"
                    onClick={() => void handleDownloadAndInstall()}
                    disabled={installing}
                  >
                    {installing ? 'Установка...' : 'Скачать и установить'}
                  </button>
                ) : (
                  <a
                    className="btn btn-xs"
                    href={checkResult.releaseUrl}
                    target="_blank"
                    rel="noreferrer"
                    style={{ textDecoration: 'none' }}
                  >
                    Открыть релиз на GitHub
                  </a>
                )}
              </div>
            </div>

            <div className="card-sub" style={{ overflowWrap: 'anywhere' }}>
              {checkResult.message}
              {checkResult.assetName ? ` · Файл: ${checkResult.assetName}` : ''}
            </div>

            {checkResult.releaseNotes.trim() && (
              <pre
                className="mono"
                style={{
                  margin: 0,
                  padding: '6px 8px',
                  borderRadius: 4,
                  background: 'var(--bg-app)',
                  border: '1px solid var(--border-hairline)',
                  fontSize: 11,
                  color: 'var(--text-secondary)',
                  maxHeight: 110,
                  overflowY: 'auto',
                  whiteSpace: 'pre-wrap',
                  overflowWrap: 'anywhere',
                }}
              >
                {checkResult.releaseNotes.trim().slice(0, 900)}
              </pre>
            )}
          </div>
        )}

        {progress && (
          <div
            className="well"
            style={{
              margin: '10px 12px 0',
              padding: 10,
              display: 'flex',
              flexDirection: 'column',
              gap: 6,
            }}
          >
            <div className="row-between wrap">
              <span
                className="mono"
                style={{
                  fontSize: 11.5,
                  color:
                    progress.stage === 'error'
                      ? 'var(--rose-bright)'
                      : 'var(--cyan-bright)',
                }}
              >
                {progress.message}
              </span>
              <span className="mono card-sub">
                {progress.progressPct}%
                {progress.totalMb > 0
                  ? ` · ${progress.downloadedMb.toFixed(2)} / ${progress.totalMb.toFixed(2)} МБ`
                  : ''}
              </span>
            </div>
            <div
              style={{
                width: '100%',
                height: 7,
                borderRadius: 999,
                background: 'var(--bg-app)',
                border: '1px solid var(--border-hairline)',
                overflow: 'hidden',
              }}
            >
              <div
                style={{
                  width: `${Math.max(0, Math.min(100, progress.progressPct))}%`,
                  height: '100%',
                  background:
                    progress.stage === 'error'
                      ? 'var(--rose-bright)'
                      : 'linear-gradient(90deg, #0891b2 0%, #22d3ee 100%)',
                  transition: 'width 0.14s ease',
                }}
              />
            </div>
          </div>
        )}

        <div
          className="row-between wrap"
          style={{ padding: '10px 12px 0', gap: 8 }}
        >
          <span className="card-sub mono">
            Лицензия: MIT · Каталог: {bundle?.updatesDir ?? 'UserData/Updates'}
          </span>
          <button
            className="btn btn-xs"
            onClick={() => setShowLicenses((v) => !v)}
          >
            {showLicenses ? 'Скрыть лицензии' : 'Открытые лицензии'}
          </button>
        </div>

        {showLicenses && bundle?.licenses && (
          <div className="table-wrap" style={{ padding: '8px 12px 0' }}>
            <table className="data-table resp-table">
              <thead>
                <tr>
                  <th>Компонент</th>
                  <th>Лицензия</th>
                  <th>Назначение</th>
                </tr>
              </thead>
              <tbody>
                {bundle.licenses.map((lic) => (
                  <tr key={lic.name}>
                    <td className="mono resp-title-cell" style={{ fontWeight: 600 }}>{lic.name}</td>
                    <td data-label="Лицензия">
                      <span className="pill pill-cyan mono">{lic.license}</span>
                    </td>
                    <td data-label="Назначение" className="resp-stack">{lic.purpose}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}

        <pre
          className="well mono"
          style={{
            margin: '10px 12px 12px',
            padding: 10,
            fontSize: 11,
            color: 'var(--text-secondary)',
            lineHeight: 1.55,
            maxHeight: 210,
            overflowY: 'auto',
            whiteSpace: 'pre-wrap',
            overflowWrap: 'anywhere',
          }}
        >
          {effectiveChangelog}
        </pre>
      </div>
    </div>
  );
}
