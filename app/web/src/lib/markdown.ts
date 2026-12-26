import DOMPurify from 'dompurify';
import { Marked } from 'marked';

const escape = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
// Typed HTML shows as text. Images are blocked so a message cannot load a remote tracker.
const marked = new Marked({ gfm: true, breaks: true, renderer: { html: ({ text }) => escape(text) } });
DOMPurify.addHook('afterSanitizeAttributes', (node) => {
  if (node.tagName === 'A') { node.setAttribute('target', '_blank'); node.setAttribute('rel', 'noopener noreferrer'); }
});
export const render = (body: string) =>
  DOMPurify.sanitize(marked.parse(body, { async: false }), { FORBID_TAGS: ['img', 'style', 'form', 'input'], FORBID_ATTR: ['style'] });
