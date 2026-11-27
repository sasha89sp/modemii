export default function App() {
  return (
    <main className="h-screen w-screen flex items-center justify-center bg-[#1c1c1c] text-neutral-100 p-6">
      <div className="max-w-lg w-full rounded-lg bg-[#242424] border border-[#383838] p-6 space-y-3">
        <h1 className="text-base font-semibold">Huawei E173 Studio (Rust + Slint)</h1>
        <p className="text-xs text-neutral-400 leading-relaxed">
          Репозиторий содержит чистый портативный десктопный проект на Rust + Slint (
          <code className="font-mono text-neutral-200">Cargo.toml</code>,{' '}
          <code className="font-mono text-neutral-200">src/core/</code>,{' '}
          <code className="font-mono text-neutral-200">src/platform/</code>,{' '}
          <code className="font-mono text-neutral-200">ui/</code>). Сборка портативного Windows x64{' '}
          <code className="font-mono text-neutral-200">.exe</code> настроена в{' '}
          <code className="font-mono text-neutral-200">.github/workflows/build.yml</code>.
        </p>
      </div>
    </main>
  );
}
