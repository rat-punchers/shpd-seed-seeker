// Offline, deterministic position-based cloth. No browser runtime.
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <vector>
#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif
using std::vector;

struct V {
    double x, y, z;
    V operator+(V b) const { return {x + b.x, y + b.y, z + b.z}; }
    V operator-(V b) const { return {x - b.x, y - b.y, z - b.z}; }
    V operator*(double t) const { return {x * t, y * t, z * t}; }
    double dot(V b) const { return x * b.x + y * b.y + z * b.z; }
    double length() const { return std::sqrt(dot(*this)); }
};
struct Link {
    int i, j;
    double rest, stiff;
};
struct Obstacle {
    V center, axis;
    double inv, radius;
};

template <class T> void read(T &x) {
    if (std::fread(&x, sizeof(T), 1, stdin) != 1)
        std::exit(1);
}
int main() {
    static_assert(sizeof(int) == 4 && sizeof(V) == 24, "Expected Python =i and =ddd layouts");
#ifdef _WIN32
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
#endif
    int w, h, m, frames;
    read(w);
    read(h);
    read(m);
    read(frames);
    double bend, dt2g, spacing;
    read(bend);
    read(dt2g);
    read(spacing);
    if (w < 3 || h < 3 || w > 512 || h > 512 || m < 0 || m > 512 || frames < 1 || frames > 4096)
        return 1;
    int n = w * h;
    vector<V> flat(n), x(n), velocity(n);
    vector<Obstacle> body;
    for (V &p : flat)
        read(p);
    for (V &p : x)
        read(p);
    for (int i = 0; i < m; ++i) {
        V a, b;
        double r;
        read(a);
        read(b);
        read(r);
        V axis = b - a;
        body.push_back({a, axis, 1. / std::max(axis.dot(axis), 1.e-9), r});
    }
    // A narrow section of the Huntress's edge is caught on her bracer.
    int catchIndex;
    read(catchIndex);
    V contact{};
    read(contact);
    auto pinned = [&](int i) { return i < w || i == catchIndex; };
    vector<Link> edges;
    auto link = [&](int i, int j, double k) {
        edges.push_back({i, j, (flat[i] - flat[j]).length(), k});
    };
    for (int i = 0; i < n; ++i) {
        if (i % w > 0)
            link(i, i - 1, .97);
        if (i >= w)
            link(i, i - w, .99);
        if (i >= w && i % w > 0) {
            link(i, i - 1 - w, .47);
            link(i - 1, i - w, .47);
        }
        // Second-neighbour chord and longer bias for resistance to bending.
        if (i % w > 1)
            link(i, i - 2, bend);
        if (i >= 2 * w)
            link(i, i - 2 * w, bend * 1.3);
        if (i >= 4 * w)
            link(i, i - 4 * w, bend * .23);
    }
    auto bodies = [&]() {
        for (int i = w; i < n; ++i) {
            if (i == catchIndex)
                continue;
            V &p = x[i];
            for (const auto &o : body) {
                V diff = p - o.center;
                double t = std::clamp(diff.dot(o.axis) * o.inv, 0., 1.);
                V d = diff - o.axis * t;
                double d2 = d.dot(d);
                if (d2 < o.radius * o.radius)
                    p = p + d * (o.radius / std::sqrt(std::max(d2, 1.e-12)) - 1.);
            }
            p.y = std::max(p.y, .72);
        }
    };
    // Broad phase for nonadjacent vertices. Check the swept order along
    // the vertical axis instead of comparing every pair of cloth points.
    vector<int> order(n);
    for (int i = 0; i < n; ++i)
        order[i] = i;
    auto self = [&]() {
        std::sort(order.begin(), order.end(),
                  [&](int i, int j) { return x[i].y == x[j].y ? i < j : x[i].y < x[j].y; });
        for (int k = 0; k < n; ++k) {
            int i = order[k];
            for (int l = k + 1; l < n; ++l) {
                int j = order[l];
                V d = x[j] - x[i];
                if (d.y > spacing)
                    break;
                if (d.dot(d) > spacing * spacing)
                    continue;
                if (std::abs(i % w - j % w) < 2 && std::abs(i / w - j / w) < 2)
                    continue;
                double f = .48 * (spacing / std::max(1.e-9, d.length()) - 1.);
                if (!pinned(i))
                    x[i] = x[i] - d * f;
                if (!pinned(j))
                    x[j] = x[j] + d * f;
            }
        }
    };
    for (int frame = 0; frame < frames; ++frame) {
        vector<V> prev = x;
        double settle = std::min(1., (frames - 1 - frame) / 53.);
        for (int i = w; i < n; ++i) {
            if (i == catchIndex) {
                x[i] = contact;
                continue;
            }
            x[i] = x[i] + velocity[i] * (.964 * std::min(1., settle * 3.5));
            x[i].y -= dt2g * (.001 + .999 * settle * settle);
        }
        const int iters = frame >= frames - 14 ? 144 : 14;
        for (int k = 0; k < iters; ++k) {
            for (int q = 0; q < (int)edges.size(); ++q) {
                const Link &e = edges[k % 2 ? edges.size() - 1 - q : q];
                if (pinned(e.i) && pinned(e.j))
                    continue;
                V d = x[e.i] - x[e.j];
                double f = e.stiff * (1. - e.rest / std::max(1.e-9, d.length()));
                if (!pinned(e.i) && !pinned(e.j))
                    f *= .5;
                if (!pinned(e.i))
                    x[e.i] = x[e.i] - d * f;
                if (!pinned(e.j))
                    x[e.j] = x[e.j] + d * f;
            }
            if (k % 4 == 3)
                self();
            if (k % 3 == 0 || k == iters - 1)
                bodies();
        }
        for (int i = w; i < n; ++i) {
            velocity[i] = x[i] - prev[i];
            if (x[i].y < .76)
                velocity[i] = velocity[i] * .53;
        }
    }
    return std::fwrite(x.data(), sizeof(V), n, stdout) == (size_t)n ? 0 : 1;
}
