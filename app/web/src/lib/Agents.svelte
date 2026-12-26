<script lang="ts">
  let { channel, changed }: { channel: string; changed: () => void } = $props();
  let a = $state({ name: '', description: '', system_prompt: '', kind: 'anthropic', base_url: 'https://api.anthropic.com', model: '', api_key: '', max_tokens: 1500 });
  let existing = $state(''), note = $state('');
  async function post(path: string, body: unknown) {
    const res = await fetch('/api' + path, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) });
    if (!res.ok) throw new Error((await res.json().catch(() => null))?.error ?? `Request failed (${res.status})`);
  }
  async function run(task: () => Promise<void>) {
    try { await task(); changed(); note = 'Saved.'; } catch (e) { note = (e as Error).message; }
  }
  const save = () => run(async () => { await post('/agents', a); a.api_key = ''; await post(`/channels/${channel}/agents`, { name: a.name }).catch(() => {}); });
  const add = () => run(() => post(`/channels/${channel}/agents`, { name: existing }));
</script>

<h3>Create or update an agent</h3>
<form onsubmit={(e) => { e.preventDefault(); save(); }}>
  <input bind:value={a.name} placeholder="Name, e.g. Sophia" aria-label="Name" required>
  <input bind:value={a.description} placeholder="Short description" aria-label="Description">
  <textarea bind:value={a.system_prompt} placeholder="Role, expertise and style" aria-label="System prompt" required></textarea>
  <select bind:value={a.kind} aria-label="API type"><option value="anthropic">Anthropic-compatible</option><option value="openai">OpenAI-compatible</option></select>
  <input bind:value={a.base_url} placeholder="Base URL" aria-label="Base URL" required>
  <input bind:value={a.model} placeholder="Model identifier" aria-label="Model" required>
  <input type="password" bind:value={a.api_key} placeholder="API key (blank keeps the saved one)" aria-label="API key" autocomplete="off">
  <input type="number" bind:value={a.max_tokens} aria-label="Maximum output tokens" min="1" max="32000">
  <button>Save agent and add to this channel</button>
</form>
<p><input bind:value={existing} placeholder="Existing agent name" aria-label="Existing agent name"> <button onclick={add}>Add to this channel</button></p>
<p role="status">{note}</p>

<style>
  form { display: grid; gap: .5rem; }
  input, textarea, select, button { font: inherit; padding: .5rem; border: 1px solid var(--line); border-radius: 4px; background: var(--bg); color: inherit; }
</style>
