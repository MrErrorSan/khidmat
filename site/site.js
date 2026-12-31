// Puts working switches over the ones in the pictures. Without this file the page shows its first picture, with MySQL on.
(() => {
  const names = ['PostgreSQL', 'MySQL', 'Redis'], on = [0, 1, 0];
  const pic = document.querySelector('.night .pic'), app = document.querySelector('.app'), view = app.querySelector('.view');
  document.documentElement.classList.add('js');

  const button = (cls, label, parent, click) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = cls;
    b.setAttribute('aria-label', label);
    b.onclick = click;
    parent.append(b);
    return b;
  };
  const row = (cls, parent) => names.map((name, i) => {
    const b = button(cls, name, parent, () => set(i, !on[i]));
    b.setAttribute('role', 'switch');
    b.style.setProperty('--i', i);
    return b;
  });
  const all = button('tap all', 'Stop all', app, () => {
    names.forEach((_, i) => set(i, false));
    taps[0].focus({preventScroll: true}); // "Stop all" goes away when nothing runs, as in the app
  });
  const shot = view.querySelector('img');
  shot.alt = shot.alt.replace(' MySQL is running.', ''); // the switches say that from here on
  const sw = row('sw', pic), taps = row('tap', app);

  // One picture for each of the 8 combinations, so the light on the wall is always the right one.
  const first = pic.querySelector('picture'), imgs = {'010': first.querySelector('img')};
  const load = key => {
    if (imgs[key]) return imgs[key];
    const p = first.cloneNode(true), img = p.querySelector('img');
    p.querySelector('source').srcset = `img/phone-${key}.webp`;
    img.className = '';
    img.alt = '';
    img.removeAttribute('fetchpriority');
    img.src = `img/night-${key}.webp`;
    pic.insertBefore(p, sw[0]);
    return imgs[key] = img;
  };
  const show = async () => {
    const key = on.join(''), img = load(key);
    if (!(img.complete && img.naturalWidth)) await img.decode().catch(() => {});
    if (on.join('') !== key) return; // switched again while this picture was loading
    for (const x of Object.values(imgs)) x.classList.toggle('now', x === img);
    imgs['010'].ariaHidden = key === '010' ? null : 'true'; // its description is only true while it shows
  };

  function set(i, v) {
    on[i] = +v;
    const n = on[0] + on[1] + on[2];
    view.dataset['abc'[i]] = on[i];
    view.dataset.n = n;
    all.disabled = !n;
    for (const b of [sw[i], taps[i]]) b.setAttribute('aria-checked', String(!!v));
    show();
  }
  names.forEach((_, i) => set(i, on[i]));

  // The other 7 pictures wait until the page itself has loaded and painted.
  const rest = () => ['000', '110', '011', '100', '001', '101', '111'].forEach(load);
  const later = () => requestAnimationFrame(() => setTimeout(rest));
  if (document.readyState === 'complete') later(); else addEventListener('load', later);
})();
