// For `bun run test` (`bun test --conditions browser`): a DOM (happy-dom)
// and .svelte files compiled for the browser, so a component test mounts a
// component and drives it.
//
// The DOM is registered before anything imports Svelte, which decides once
// whether it runs in a browser. The browser condition gives `svelte` its
// client entry, where `mount` runs. The compiler is imported up front and
// `setup` stays synchronous: Bun does not wait for an async `setup`.
import { GlobalRegistrator } from '@happy-dom/global-registrator';
import { plugin } from 'bun';
import { compile, compileModule } from 'svelte/compiler';

GlobalRegistrator.register({ url: 'http://localhost/' });

const ts = new Bun.Transpiler({ loader: 'ts' });

plugin({
  name: 'svelte',
  setup(build) {
    build.onLoad({ filter: /\.svelte$/ }, async ({ path }) => ({
      contents: compile(await Bun.file(path).text(), { filename: path, generate: 'client', dev: false }).js.code,
      loader: 'js'
    }));
    // Runes outside a component, for a test's reactive props.
    build.onLoad({ filter: /\.svelte\.ts$/ }, async ({ path }) => ({
      contents: compileModule(ts.transformSync(await Bun.file(path).text()), { filename: path, generate: 'client', dev: false }).js.code,
      loader: 'js'
    }));
  }
});
