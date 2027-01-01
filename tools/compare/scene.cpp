// Plays a scene file on the Android app's C++ engine and writes the sound as raw floats. See examples/compare.rs.
#include ENGINE
#include <cstdio>
#include <cstdlib>
#include <cstring>
static FILE* in; static int I() { int x; if (fscanf(in, "%d", &x) != 1) exit(3); return x; }
static float F() { unsigned u; if (fscanf(in, "%x", &u) != 1) exit(3); float f; memcpy(&f, &u, 4); return f; }
int main(int, char** a) {
    in = fopen(a[1], "r"); FILE* out = fopen(a[2], "wb"); char w[32]; auto* e = new Engine();
    while (fscanf(in, "%31s", w) == 1) {
        if (!strcmp(w, "new")) { delete e; e = new Engine(); }
        else if (!strcmp(w, "set")) { int b = I(), i = I(); float v = F(); e->set(b, i, v, I()); }
        else if (!strcmp(w, "cmd")) { int t = I(), k = I(), x = I(); e->send({t, k, x, F()}); }
        else if (!strcmp(w, "flags")) { e->bpm = F(); e->swing = F(); e->songMode = I(); e->metro = I(); e->tapeStop = I(); e->stem = I(); }
        else if (!strcmp(w, "clip")) { int t = I(), s = I(); auto* c = new Clip(); c->len = I(); int n = I(); while (n--) { Note q; q.start = I(); q.len = I(); q.pitch = I(); q.vel = F(); c->notes.push_back(q); } n = I(); while (n--) { Lane l; l.param = I(); int m = I(); while (m--) l.v.push_back(F()); c->lanes.push_back(l); } e->putClip(t, s, c); }
        else if (!strcmp(w, "song")) { auto* s = new Song(); s->end = I(); s->loop = I(); s->loopA = I(); s->loopB = I(); int n = I(); while (n--) { int t = I(); Block b{}; b.start = I(); b.len = I(); b.clip = I(); s->b[t].push_back(b); } e->putSong(s); }
        else if (!strcmp(w, "sample")) { int t = I(), p = I(); auto* s = new Sample(); s->rate = F(); int n = I(); while (n--) { s->l.push_back(F()); s->r.push_back(F()); } e->putSample(t, p, s); }
        else if (!strcmp(w, "run")) { int n = I(); std::vector<float> b((size_t)n * 2); e->render(b.data(), n); fwrite(b.data(), 4, b.size(), out); }
        else return 4;
    }
    return fclose(out);
}
