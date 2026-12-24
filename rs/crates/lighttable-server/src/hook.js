// Runs first in every HTML page of an artifact. The page is isolated and cannot open anything outside of itself:
// links that lead out are reported to Lighttable, which shows the target and asks the person first, and so are files of
// the artifact that a link wants to save.
(() => {
  'use strict';
  const here = new URL(location.href);
  // everything of this artifact: /content/<token>/files/
  const base = here.origin + here.pathname.split('/').slice(0, 4).join('/') + '/';
  const report = (url) => parent.postMessage({ type: 'lighttable:open', url }, here.origin);
  const resolve = (address) => {
    try {
      return new URL(address, document.baseURI);
    } catch {
      return null;
    }
  };
  const open = (address) => {
    const url = resolve(address);
    if (url === null) return;
    if (url.href.startsWith(base)) location.assign(url.href);
    else if (['http:', 'https:', 'mailto:'].includes(url.protocol)) report(url.href);
  };
  const follow = (event) => {
    if (event.defaultPrevented) return;
    const isLink = (node) => node instanceof Element && node.matches('a, area') && node.hasAttribute('href');
    const link = event.composedPath().find(isLink);
    if (link === undefined) return;
    const address = typeof link.href === 'string' ? link.href : link.href.baseVal;
    const url = resolve(address);
    const staysHere = url !== null && url.href.startsWith(base);
    const opensHere = event.type === 'click' && ['', '_self'].includes(link.getAttribute('target') ?? '');
    // the browser follows links inside the artifact by itself
    if (staysHere && opensHere && !link.hasAttribute('download')) return;
    event.preventDefault();
    if (staysHere && link.hasAttribute('download')) {
      // the frame may not save anything: a browser would fetch a file to save from anywhere
      const path = decodeURIComponent(url.pathname.slice(new URL(base).pathname.length));
      parent.postMessage({ type: 'lighttable:save', path }, here.origin);
      return;
    }
    open(address);
  };
  // in the bubbling phase and last, so that the page's own handlers come first
  addEventListener('click', follow);
  addEventListener('auxclick', follow);
  window.open = (address) => {
    if (address !== undefined && address !== '') open(address);
    return null;
  };
  // no content policy covers connections between browsers
  for (const name of ['RTCPeerConnection', 'webkitRTCPeerConnection', 'RTCDataChannel', 'WebTransport']) {
    delete window[name];
  }
})();
