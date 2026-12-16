<script>
  import { renderWallaceMarkdown } from './markdown.js';

  let { text } = $props();
  const html = $derived(renderWallaceMarkdown(text));
  let linkError = $state(false);

  // Links open in the system browser through the main process.
  function openDesktopLinks(node) {
    function onClick(event) {
      const link = event.target.closest('a[href]');
      if (!link || !window.grundyoke) return;
      event.preventDefault();
      linkError = false;
      window.grundyoke.openLink(link.href).catch(() => { linkError = true; });
    }
    node.addEventListener('click', onClick);
    return { destroy: () => node.removeEventListener('click', onClick) };
  }
</script>

<div class="message-text markdown" use:openDesktopLinks>
  {@html html}
</div>
{#if linkError}<small role="alert">Could not open the link in your browser.</small>{/if}

<style>
  .markdown { min-width: 0; overflow-wrap: anywhere; font-size: 13px; line-height: 1.8; color: #d1dbe9; }
  .markdown > :global(*) { margin-block: 0 0.8em; }
  .markdown > :global(:last-child) { margin-bottom: 0; }
  .markdown :global(:is(h1, h2, h3, h4, h5, h6)) { line-height: 1.35; color: #edf1fa; font-weight: 650; }
  .markdown :global(h1) { font-size: 21px; }
  .markdown :global(h2) { font-size: 18px; }
  .markdown :global(h3) { font-size: 15px; }
  .markdown :global(:is(h4, h5, h6)) { font-size: 13px; }
  .markdown :global(:is(ul, ol)) { padding-inline-start: 1.5em; }
  .markdown :global(li > p) { margin-block: 0.35em; }
  .markdown :global(a) { color: #ceb7f0; text-decoration: underline; text-underline-offset: 0.2em; }
  .markdown :global(blockquote) { border-inline-start: 2px solid #7f699a; padding-inline-start: 12px; margin-inline: 0; color: #aebdd0; }
  .markdown :global(blockquote > :last-child) { margin-bottom: 0; }
  .markdown :global(:is(code, pre)) { font-family: ui-monospace, monospace; font-size: 0.95em; background: #131d2a; }
  .markdown :global(:not(pre) > code) { padding: 0.1em 0.35em; border-radius: 4px; }
  .markdown :global(pre) { overflow-x: auto; padding: 10px 12px; border: 1px solid #29364a; border-radius: 6px; white-space: pre; }
  .markdown :global(pre code) { font-size: inherit; }
  .markdown :global(table) { width: 100%; border-collapse: collapse; }
  .markdown :global(:is(th, td)) { padding: 5px 9px; border: 1px solid #344256; }
  .markdown :global(th) { background: #131d2a; text-align: start; }
  .markdown :global(hr) { border: 0; border-top: 1px solid #344256; }
  small { color: #f0a9a9; }
</style>
