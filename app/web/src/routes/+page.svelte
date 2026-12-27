<script lang="ts">
  import { onMount } from 'svelte';
  import Chat from '$lib/Chat.svelte';
  let settings = $state(false);
  type Me = { id: string; is_admin: boolean; must_change_password: boolean };
  type Person = { id: string; username: string; display_name: string; active: boolean };

  let me = $state<Me | null>(null), people = $state<Person[]>([]);
  let loading = $state(true), busy = $state(false), error = $state(''), notice = $state('');
  let username = $state(''), password = $state('');
  let newUser = $state(''), newName = $state('');

  async function api(path: string, body?: unknown, method = body ? 'POST' : 'GET') {
    const res = await fetch('/api' + path, {
      method, headers: body ? { 'content-type': 'application/json' } : {},
      body: body ? JSON.stringify(body) : undefined
    });
    const data = res.status === 204 ? null : await res.json().catch(() => null);
    if (res.status === 401 && path === '/me') return null;
    if (!res.ok) throw new Error(data?.error ?? `Request failed (${res.status})`);
    return data;
  }
  async function refresh() {
    me = await api('/me');
    people = me?.is_admin && !me.must_change_password ? await api('/admin/users') : [];
  }
  async function run(task: () => Promise<void>) {
    busy = true; error = ''; notice = '';
    try { await task(); } catch (e) { error = (e as Error).message; }
    busy = false;
  }
  onMount(async () => { await run(refresh); loading = false; });

  const login = () => run(async () => { await api('/login', { username, password }); password = ''; await refresh(); });
  const logout = () => run(async () => { await api('/logout', undefined, 'POST'); me = null; people = []; });
  const change = (event: SubmitEvent) => {
    event.preventDefault();
    const form = event.currentTarget as HTMLFormElement;
    // Autofill can change the inputs without firing the events Svelte bindings need.
    const fields = new FormData(form);
    return run(async () => {
      await api('/password', { current: fields.get('current'), new: fields.get('new') });
      form.reset();
      await refresh();
      notice = 'Password changed.';
    });
  };
  const add = () => run(async () => {
    const r = await api('/admin/users', { username: newUser, display_name: newName });
    const who = newUser; newUser = newName = ''; await refresh();
    notice = `Temporary password for ${who}: ${r.temporary_password} (shown once)`;
  });
  const reset = (p: Person) => run(async () => {
    const r = await api(`/admin/users/${p.id}/reset`, undefined, 'POST');
    notice = `Temporary password for ${p.username}: ${r.temporary_password} (shown once)`;
  });
  const deactivate = (p: Person) => run(async () => {
    await api(`/admin/users/${p.id}/deactivate`, undefined, 'POST'); await refresh(); notice = `${p.display_name} deactivated.`;
  });
</script>

<main>
  <header><h1>Discussion</h1>{#if me && !me.must_change_password}<button class="quiet" onclick={() => (settings = !settings)}>{settings ? 'Chat' : 'Settings'}</button>{/if}{#if me}<button class="quiet" onclick={logout}>Log out</button>{/if}</header>
  {#if error}<p class="message error" role="alert">{error}</p>{/if}
  {#if notice}<p class="message" role="status">{notice}</p>{/if}

  {#if loading}<p>Loading…</p>
  {:else if !me}
    <form onsubmit={(e) => { e.preventDefault(); login(); }}>
      <label>Username <input bind:value={username} autocomplete="username" required></label>
      <label>Password <input type="password" bind:value={password} autocomplete="current-password" required></label>
      <button disabled={busy}>Log in</button>
    </form>
  {:else if !settings && !me.must_change_password}
    <Chat isAdmin={me.is_admin} meId={me.id} />
  {:else}
    <form onsubmit={change}>
      <h2>{me.must_change_password ? 'Choose a new password to continue' : 'Change password'}</h2>
      {#if me.must_change_password}<p>Enter the temporary password you used to log in, then choose a different one.</p>{/if}
      <label>Current password <input name="current" type="password" autocomplete="current-password" required></label>
      <label>New password (12 characters or more) <input name="new" type="password" autocomplete="new-password" minlength="12" required></label>
      <button disabled={busy}>Change password</button>
    </form>
    {#if me.is_admin && !me.must_change_password}
      <h2>People</h2>
      <ul>
        {#each people as p (p.id)}
          <li><span>{p.display_name} <small>@{p.username}{p.active ? '' : ', deactivated'}</small></span>
            {#if p.id !== me.id && p.active}
              <span><button class="quiet" disabled={busy} onclick={() => reset(p)}>Reset password</button>
              <button class="quiet" disabled={busy} onclick={() => deactivate(p)}>Deactivate</button></span>
            {/if}</li>
        {/each}
      </ul>
      <form onsubmit={(e) => { e.preventDefault(); add(); }}>
        <label>Username <input bind:value={newUser} required></label>
        <label>Display name <input bind:value={newName} required></label>
        <button disabled={busy}>Add person</button>
      </form>
    {/if}
  {/if}
</main>

<style>
  :global(:root) { color-scheme: light dark; --bg: #eef1f4; --ink: #1b2430; --accent: #3b4cca; --line: #c5ccd6; }
  @media (prefers-color-scheme: dark) { :global(:root) { --bg: #171c24; --ink: #e8ecf2; --accent: #a5b0ff; --line: #3a4453; } }
  :global(body) { margin: 0; background: var(--bg); color: var(--ink); font: 1rem/1.5 system-ui, sans-serif; }
  main { max-width: 34rem; margin: 0 auto; padding: 1.5rem 1rem; }
  header, li { display: flex; justify-content: space-between; align-items: center; gap: .5rem; flex-wrap: wrap; }
  h1, h2 { font-family: Georgia, serif; font-weight: 400; }
  h2 { font-size: 1.25rem; margin-top: 2rem; }
  form, label { display: grid; gap: .35rem; }
  form { gap: 1rem; margin-top: 1rem; }
  ul { list-style: none; padding: 0; }
  li { padding: .6rem 0; border-bottom: 1px solid var(--line); }
  input, button { font: inherit; padding: .55rem .7rem; border-radius: 4px; border: 1px solid var(--line); background: transparent; color: inherit; }
  button { background: var(--accent); border-color: var(--accent); color: var(--bg); cursor: pointer; }
  button.quiet { background: none; color: var(--accent); }
  .message { border-left: 3px solid var(--accent); padding-left: .75rem; overflow-wrap: anywhere; }
  .error { border-color: #c2413b; }
</style>
