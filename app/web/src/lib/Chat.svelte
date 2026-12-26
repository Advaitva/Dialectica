<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { render } from './markdown';
  import Agents from './Agents.svelte';
  let agents = $state<{ name: string; description: string }[]>([]);
  let { isAdmin, meId }: { isAdmin: boolean; meId: string } = $props();
  type Channel = { id: string; name: string; description: string };
  type Msg = { seq: number; id: string; body: string; at: string; author: string; rev: number; user_id: string; reply_to: string | null; deleted: boolean; edited: boolean; agent: boolean; status: string };
  let replyTo = $state<Msg | null>(null), editing = $state<Msg | null>(null);
  let channels = $state<Channel[]>([]), selected = $state(''), messages = $state<Msg[]>([]);
  let draft = $state(''), error = $state(''), online = $state(false), busy = $state(false);
  let name = $state(''), member = $state(''), log = $state<HTMLElement>();
  let pending = { id: '', key: '' }, queue = Promise.resolve();

  async function api(path: string, body?: unknown, method = body ? 'POST' : 'GET') {
    const res = await fetch('/api' + path, { method, headers: body ? { 'content-type': 'application/json' } : {}, body: body ? JSON.stringify(body) : undefined });
    const data = await res.json().catch(() => null);
    if (!res.ok) throw new Error(data?.error ?? `Request failed (${res.status})`);
    return data;
  }
  async function attempt(task: () => Promise<void>) {
    try { error = ''; await task(); } catch (e) { error = (e as Error).message; }
  }
  // One fetch at a time, always resuming after the last message held.
  function sync() {
    queue = queue.then(() => attempt(async () => {
      const id = selected;
      while (id && id === selected) {
        const page: Msg[] = await api(`/channels/${id}/messages?after=${messages.reduce((a, m) => Math.max(a, m.rev), 0)}`);
        if (id !== selected) return;
        const atEnd = !log || log.scrollHeight - log.scrollTop - log.clientHeight < 80;
        let added = false;
        for (const m of page) {
          const i = messages.findIndex((x) => x.id === m.id);
          if (i < 0) { messages.push(m); added = true; } else messages[i] = m;
        }
        messages.sort((a, b) => a.seq - b.seq);
        if ((added || page.length) && atEnd) { await tick(); log?.scrollTo(0, log.scrollHeight); }
        if (page.length < 200) return;
      }
    }));
  }
  const loadAgents = () => attempt(async () => {
    const id = selected, list = await api(`/channels/${id}/agents`);
    if (id === selected) agents = list;
  });
  function open(id: string) { selected = id; messages = []; replyTo = null; if (editing) draft = ''; editing = null; agents = []; loadAgents(); sync(); }
  const load = () => attempt(async () => {
    channels = await api('/channels');
    if (!selected && channels.length) open(channels[0].id);
  });
  onMount(() => {
    let ws: WebSocket, timer: number, closed = false;
    const connect = () => {
      ws = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/api/ws`);
      ws.onopen = () => { online = true; load(); sync(); };
      ws.onmessage = (e) => {
        if (e.data === 'sync' || !channels.some((c) => c.id === e.data)) load();
        if (e.data === 'sync' || e.data === selected) sync();
      };
      ws.onclose = () => { online = false; if (!closed) timer = window.setTimeout(connect, 2000); };
    };
    load(); connect();
    return () => { closed = true; clearTimeout(timer); ws.close(); };
  });

  async function send() {
    const body = draft, channel = selected, target = editing, reply = replyTo?.id ?? null, key = channel + reply + body;
    if (!body.trim() || !channel || busy) return;
    if (pending.key !== key) pending = { id: crypto.randomUUID(), key };
    busy = true;
    await attempt(async () => {
      if (target) await api(`/channels/${channel}/messages/${target.id}`, { body }, 'PUT');
      else await api(`/channels/${channel}/messages`, { client_id: pending.id, body, reply_to: reply });
      pending = { id: '', key: '' };
      editing = null; replyTo = null;
      if (draft === body) draft = '';
      sync();
    });
    busy = false;
  }
  const quote = (id: string) => {
    const m = messages.find((x) => x.id === id);
    return !m ? '' : m.deleted ? 'Deleted message' : `${m.author}: ${m.body.slice(0, 120)}`;
  };
  function startEdit(m: Msg) { editing = m; replyTo = null; draft = m.body; }
  function cancel() { if (editing) draft = ''; editing = null; replyTo = null; }
  async function remove(m: Msg) {
    if (!confirm('Delete this message for everyone?')) return;
    await attempt(async () => { await api(`/channels/${selected}/messages/${m.id}`, undefined, 'DELETE'); if (editing?.id === m.id) cancel(); sync(); });
  }
  const create = () => attempt(async () => { const c = await api('/channels', { name }); name = ''; await load(); open(c.id); });
  async function add() {
    await attempt(async () => {
      const res = await fetch(`/api/channels/${selected}/members`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ username: member }) });
      if (!res.ok) throw new Error((await res.json()).error);
      member = '';
    });
  }
</script>

<nav>
  {#each channels as c (c.id)}<button aria-pressed={c.id === selected} onclick={() => open(c.id)}># {c.name}</button>{/each}
</nav>
{#if !online}<p role="status">Reconnecting…</p>{/if}
{#if error}<p role="alert">{error}</p>{/if}
{#if selected}
  <div class="log" bind:this={log}>
    {#each messages as m (m.id)}
      <article>
        <strong>{m.author}</strong>{#if m.agent} <small>AI</small>{/if} <small>{new Date(m.at).toLocaleString()}{m.edited && !m.deleted ? ', edited' : ''}</small>
        {#if m.reply_to}<blockquote>{quote(m.reply_to)}</blockquote>{/if}
        {#if m.deleted}<p><em>Message deleted</em></p>
        {:else}
          <div class="body">{@html render(m.body)}</div>
          {#if m.status === 'streaming'}<small role="status">Writing… <button onclick={() => attempt(async () => { await api(`/channels/${selected}/messages/${m.id}/cancel`, undefined, 'POST'); sync(); })}>Stop</button></small>
          {:else if m.status !== 'complete'}<small>Reply {m.status}</small>{/if}
          <div class="actions">
            <button onclick={() => { cancel(); replyTo = m; }}>Reply</button>
            {#if m.user_id === meId}<button onclick={() => startEdit(m)}>Edit</button>{/if}
            {#if m.user_id === meId || isAdmin}<button onclick={() => remove(m)}>Delete</button>{/if}
          </div>
        {/if}
      </article>
    {:else}<p>No messages yet. Say something.</p>{/each}
  </div>
  {#if editing || replyTo}
    <p>{editing ? 'Editing your message' : `Replying to ${quote(replyTo!.id)}`} <button onclick={cancel}>Cancel</button></p>
  {/if}
  {#if agents.length}
    <p>{#each agents as g (g.name)}<button title={g.description} onclick={() => (draft = `@${g.name} ${draft}`)}>@{g.name}</button> {/each}
      <small>Mentioning an agent sends recent messages to its AI provider.</small></p>
  {/if}
  <textarea bind:value={draft} rows="3" maxlength="8000" aria-label="Message" placeholder="Write a message"
    onkeydown={(e) => { if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); send(); } }}></textarea>
  <button onclick={send} disabled={busy}>{editing ? 'Save' : 'Send'}</button>
{:else}<p>You are not in a channel yet.</p>{/if}
{#if isAdmin}
  <details><summary>Manage channels</summary>
    <p><input bind:value={name} aria-label="New channel name" placeholder="New channel name"> <button onclick={create}>Create channel</button></p>
    {#if selected}<p><input bind:value={member} aria-label="Username to add" placeholder="Username"> <button onclick={add}>Add to this channel</button></p>{/if}
    {#if selected}<Agents channel={selected} changed={loadAgents} />{/if}
  </details>
{/if}

<style>
  nav { display: flex; gap: .5rem; flex-wrap: wrap; margin-bottom: .75rem; }
  .log { height: 55vh; overflow-y: auto; border-block: 1px solid var(--line); }
  .log p { margin: .25rem 0 .5rem; }
  article { margin: .75rem 0; overflow-wrap: anywhere; }
  blockquote, .body :global(blockquote) { margin: .25rem 0; padding-left: .6rem; border-left: 3px solid var(--line); }
  .body :global(pre) { overflow-x: auto; padding: .6rem; border: 1px solid var(--line); border-radius: 4px; }
  .body :global(table) { display: block; overflow-x: auto; }
  .actions button { border: 0; padding: 0 .4rem 0 0; color: var(--accent); font-size: .85rem; }
  textarea { box-sizing: border-box; width: 100%; margin: .75rem 0 .5rem; }
  textarea, input, button { font: inherit; padding: .5rem .7rem; border-radius: 4px; border: 1px solid var(--line); background: transparent; color: inherit; }
  button { cursor: pointer; }
  button[aria-pressed='true'] { border-color: var(--accent); color: var(--accent); font-weight: 600; }
  details { margin-top: 1.5rem; }
</style>
