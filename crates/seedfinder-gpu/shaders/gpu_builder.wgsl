// Stage-B GPU Regular Builder: unified LoopBuilder + FigureEightBuilder with single-call-site
// placement state machine (`32` threads/WG, 24 KiB WG RAM <= 28 KiB).

fn attempt_build(
    is_fig8: bool, depth: u32, ci: f32, co: f32, lm_io: ptr<function, u32>, rng: ptr<function, Lcg48>,
) -> bool {
    if (!setup_rooms(rng) || g_ent == NONE_U32) { return false; }
    var anchor = g_ent;
    var deck = vec3<f32>(2.0, 2.0, 1.0);
    var start_ang = 0.0;
    var on_first = 0u;
    let halves = select(1u, 2u, is_fig8);
    if (!is_fig8) {
        let _sz = set_size_flat(g_ent, rng); set_pos_flat(g_ent, 0, 0);
        start_ang = f32(lcg_next_bits24(rng)) * ANGLE_SCALE_24;
        if (!b12_insert(&g_main, &g_main_len, 0u, g_ent)) { return false; }
        if (g_exit != NONE_U32 && !b12_insert(&g_main, &g_main_len, (g_main_len + 1u) / 2u, g_exit)) { return false; }
    } else {
        var lm = *lm_io;
        if (lm == NONE_U32) {
            for (var i = 0u; i < g_main_len; i = i + 1u) {
                let r = b12_get(&g_main, i); let rl = r_limits(r);
                var rep = lm == NONE_U32;
                if (!rep) { let ll = r_limits(lm); rep = (ll.x * ll.z) < (rl.x * rl.z); }
                if (flat_max_conn(r, 0u) >= 4u && rep) { lm = r; }
            }
            if (g_multi_len > 0u) {
                let first = b12_remove_at(&g_multi, &g_multi_len, 0u);
                if (!b12_push(&g_main, &g_main_len, first)) { return false; }
            }
            *lm_io = lm;
        }
        if (lm == NONE_U32) { return false; }
        if (lm >= g_rcnt) { g_fb = true; return false; }
        anchor = lm;
        b12_remove_first(&g_main, &g_main_len, lm); b12_remove_first(&g_multi, &g_multi_len, lm);
        start_ang = f32(lcg_next_bits24(rng)) * ANGLE_SCALE_24;
        on_first = g_main_len / 2u;
        if ((g_main_len & 1u) != 0u) { on_first = on_first + lcg_next_int_bound(rng, 2u); }
    }
    g_l1_len = 0u; g_l2_len = 0u;
    for (var h = 0u; h < halves; h = h + 1u) {
        g_cbr_len = 0u;
        if (!is_fig8) {
            for (var i = 0u; i < g_main_len; i = i + 1u) { if (!b12_push(&g_conn_br, &g_cbr_len, b12_get(&g_main, i))) { return false; } }
        } else {
            if (!b12_push(&g_conn_br, &g_cbr_len, anchor)) { return false; }
            let lo = select(on_first, 0u, h == 0u); let hi = select(g_main_len, on_first, h == 0u);
            for (var i = lo; i < hi; i = i + 1u) { if (!b12_push(&g_conn_br, &g_cbr_len, b12_get(&g_main, i))) { return false; } }
            let mid_r = select(g_exit, g_ent, h == 0u);
            if (mid_r != NONE_U32 && !b12_insert(&g_conn_br, &g_cbr_len, (g_cbr_len + 1u) / 2u, mid_r)) { return false; }
        }
        if (!expand_loop_tunnels(h == 0u, &deck, depth, rng)) { return false; }
    }
    if (is_fig8) { let _sz = set_size_flat(anchor, rng); set_pos_flat(anchor, 0, 0); }

    // Unified 4-phase placement loop: SINGLE call site for `angle_between_pts` & `place_room`.
    var phase = 0u; var half = 0u; var lidx = 1u; var prev = anchor; var shop_done = false;
    var c1 = vec2<f32>(0.0, 0.0); var c2 = vec2<f32>(0.0, 0.0); var first_mask = vec2<u32>(0u, 0u);
    let br_def = vec3<f32>(1.0, 1.0, 0.0); var br_deck = br_def;
    var br_ridx = 0u; var br_failed = 0u; var br_step = 0u; var br_nconn = 0u; var br_cur = 0u;
    var s_act = 0u; var s_rcnt = 0u; var s_ecnt = 0u; var s_eov = false;

    loop {
        var pr_prev = 0u; var pr_next = 0u; var pr_tries = 1u; var pr_mode = 0u;
        var pr_ang = 0.0; var pr_ctr = vec2<f32>(0.0, 0.0); var pr_l1 = false;
        if (phase == 0u) {
            let llen = select(g_l2_len, g_l1_len, half == 0u);
            if (lidx >= llen) { phase = 1u; continue; }
            let room = select(b12_get(&g_loop2, lidx), b12_get(&g_loop1, lidx), half == 0u);
            var fb = g_fb;
            let pct = f32_div_guarded(f32(lidx), f32(llen), &fb);
            var ta = 0.0;
            if (!fb && co == 0.0 && (pct == 0.25 || pct == 0.5 || pct == 0.75)) {
                let lin = df64_two_prod(df64_two_sum(1.0, -ci).x, pct).x;
                let cv = df64_two_sum(df64_two_prod(ci, pct).x, lin).x;
                ta = df64_two_prod(360.0, cv).x;
            } else if (!fb) {
                ta = df64_curve_guarded(pct, 2, ci, co, &fb);
            }
            if (fb) { g_fb = true; return false; }
            pr_prev = prev; pr_next = room; pr_ang = select(start_ang + 180.0, start_ang, half == 0u) + ta;
        } else if (phase == 1u) {
            if (connect_rooms(prev, anchor, rng)) {
                if (half + 1u < halves) { half = 1u; lidx = 1u; prev = anchor; phase = 0u; }
                else { phase = 2u; }
                continue;
            }
            if (g_fb) { return false; }
            let tid = create_conn_room(depth, rng);
            if (g_fb) { return false; }
            pr_prev = prev; pr_next = tid; pr_mode = 1u;
            pr_ctr = room_center_f(wg_bounds[g_lid][anchor]); pr_l1 = !is_fig8;
        } else if (phase == 2u) {
            if (!shop_done && g_shop != NONE_U32) {
                pr_prev = g_ent; pr_next = g_shop; pr_tries = 11u; pr_mode = 2u; pr_l1 = !is_fig8;
                shop_done = true;
            } else {
                for (var h = 0u; h < halves; h = h + 1u) {
                    let ctr = loop_center_g(h == 0u);
                    if (h == 0u) { c1 = ctr; c2 = ctr; } else { c2 = ctr; }
                }
                if (g_fb) { return false; }
                g_w_len = 0u; first_mask = vec2<u32>(0u, 0u);
                for (var i = 0u; i < g_l1_len; i = i + 1u) {
                    let id = b12_get(&g_loop1, i);
                    if (is_fig8) { first_mask = u64_or_bit(first_mask, id); }
                    if (!bw_push(id)) { return false; }
                }
                if (is_fig8) {
                    for (var i = 0u; i < g_l2_len; i = i + 1u) { if (!bw_push(b12_get(&g_loop2, i))) { return false; } }
                    bw_remove_first(anchor);
                }
                if (!weight_weighted_list()) { return false; }
                g_main_len = 0u;
                for (var i = 0u; i < g_multi_len; i = i + 1u) { if (!b12_push(&g_main, &g_main_len, b12_get(&g_multi, i))) { return false; } }
                for (var i = 0u; i < g_single_len; i = i + 1u) { if (!b12_push(&g_main, &g_main_len, b12_get(&g_single, i))) { return false; } }
                phase = 3u; continue;
            }
        } else {
            if (br_ridx >= g_main_len) { break; }
            let room = b12_get(&g_main, br_ridx);
            if (br_step == 0u) {
                if (br_failed > 100u) { return false; }
                g_cbr_len = 0u; s_act = g_act_len; s_rcnt = g_rcnt; s_ecnt = g_ecnt; s_eov = g_eov;
                loop {
                    br_cur = bw_get(lcg_next_int_bound(rng, g_w_len));
                    if (!(r_is_secret(room) && r_is_conn(br_cur))) { break; }
                }
                br_nconn = selected_chance_3(&br_deck, br_def, rng); dec_deck_3(&br_deck, br_nconn);
            }
            if (br_step < br_nconn) {
                var tid = 0u;
                if (r_is_secret(room)) { tid = push_conn_room(KIND_MAZE); } else { tid = create_conn_room(depth, rng); }
                if (g_fb) { return false; }
                pr_next = tid; pr_tries = 3u;
            } else {
                pr_next = room; pr_tries = 10u;
            }
            pr_prev = br_cur; pr_mode = 3u;
            pr_ctr = select(c1, select(c2, c1, u64_has(first_mask, br_cur)), is_fig8);
        }

        var to_c = pr_ang;
        if (pr_mode == 1u || pr_mode == 3u) {
            let rc = room_center_f(wg_bounds[g_lid][pr_prev]);
            var fb = g_fb; to_c = angle_between_pts(rc.x, rc.y, pr_ctr.x, pr_ctr.y, &fb);
            if (fb) { g_fb = true; return false; }
            if (pr_mode == 3u && to_c < 0.0) { to_c = to_c + 360.0; }
        }
        var placed = false;
        for (var t = 0u; t < pr_tries; t = t + 1u) {
            var tgt = to_c;
            if (pr_mode == 2u) { tgt = f32(lcg_next_bits24(rng)) * ANGLE_SCALE_24; }
            else if (pr_mode == 3u) { tgt = random_angle_from_target(to_c, rng); }
            let ok = place_room(pr_prev, pr_next, tgt, pr_l1, rng);
            if (g_fb) { return false; }
            if (ok) { placed = true; break; }
        }

        if (phase < 3u) {
            if (!placed) { return false; }
            if (phase == 0u) {
                prev = pr_next; lidx = lidx + 1u;
                if (pr_next >= g_base_rcnt && !b12_push(&g_active, &g_act_len, pr_next)) { return false; }
            } else if (phase == 1u) {
                if (!push_loop_room(half == 0u, pr_next) || !b12_push(&g_active, &g_act_len, pr_next)) { return false; }
                prev = pr_next;
            }
        } else if (!placed) {
            rollback_branch(pr_next, s_act, s_rcnt, s_ecnt, s_eov);
            br_failed = br_failed + 1u; br_step = 0u;
        } else if (br_step < br_nconn) {
            if (!b12_push(&g_conn_br, &g_cbr_len, pr_next) || !b12_push(&g_active, &g_act_len, pr_next)) { return false; }
            br_cur = pr_next; br_step = br_step + 1u;
        } else {
            for (var ci = 0u; ci < g_cbr_len; ci = ci + 1u) {
                if (lcg_next_int_bound(rng, 3u) <= 1u && !bw_push(b12_get(&g_conn_br, ci))) { return false; }
            }
            if (flat_max_conn(pr_next, 0u) > 1u && lcg_next_int_bound(rng, 3u) == 0u) {
                let reps = select(1u, r_size_factor(pr_next) * r_size_factor(pr_next), r_is_std(pr_next));
                for (var k = 0u; k < reps; k = k + 1u) { if (!bw_push(pr_next)) { return false; } }
            }
            br_ridx = br_ridx + 1u; br_step = 0u;
        }
    }
    return find_neighbours_all() && add_extra_connections(rng);
}

fn finalize_export(
    rng_u64: U64LoHi, depth: u32, bkind: u32, ci: f32, co: f32, status: u32, attempts: u32,
) {
    graphs_out[g_gid].rng_state = rng_u64;
    graphs_out[g_gid].depth = depth;
    graphs_out[g_gid].room_count = g_rcnt;
    graphs_out[g_gid].builder_kind = bkind;
    graphs_out[g_gid].curve_intensity = ci;
    graphs_out[g_gid].curve_offset = co;
    graphs_out[g_gid].status_flags = status;
    var ent = NONE_U32; var exit_r = NONE_U32; var conn_sum = 0u;
    for (var i = 0u; i < g_rcnt; i = i + 1u) {
        if (r_is_ent(i)) { ent = i; }
        if (r_is_exit(i)) { exit_r = i; }
        conn_sum = conn_sum + r_conn_len(i);
        let b = wg_bounds[g_lid][i];
        graphs_out[g_gid].rooms[i].bounds = array<i32, 4>(b.x, b.y, b.z, b.w);
        graphs_out[g_gid].rooms[i].aux_index = i;
    }
    let z4 = array<u32, 4>(0u, 0u, 0u, 0u);
    let zr = FlatRoomMeta(array<i32, 4>(0, 0, 0, 0), 0u, 0u, 0u, 0u);
    for (var i = g_rcnt; i < 48u; i = i + 1u) {
        graphs_out[g_gid].rooms[i] = zr;
        graphs_out[g_gid].nb_mask[i] = vec2<u32>(0u, 0u); graphs_out[g_gid].conn_mask[i] = vec2<u32>(0u, 0u);
        graphs_out[g_gid].nb_list_u32[i] = z4; graphs_out[g_gid].conn_list_u32[i] = z4;
    }
    graphs_out[g_gid].edge_header = array<u32, 4>(conn_sum >> 1u, ent, exit_r, attempts);
}

@compute @workgroup_size(32, 1, 1)
fn gpu_builder(@builtin(global_invocation_id) gid3: vec3<u32>, @builtin(local_invocation_id) lid3: vec3<u32>) {
    let gid = gid3.x;
    if (gid >= dispatch_info.x) { return; }
    g_gid = gid; g_lid = lid3.x; g_fb = false;
    let in_rng = graphs_in[gid].rng_state;
    let depth = graphs_in[gid].depth;
    let rcnt = graphs_in[gid].room_count;
    let bkind = graphs_in[gid].builder_kind;
    let ci = graphs_in[gid].curve_intensity;
    let co = graphs_in[gid].curve_offset;
    let single_mode = graphs_in[gid].edge_header[3] == 1u;

    var out_rng = in_rng;
    var out_status = GRAPH_STATUS_NEEDS_CPU_FALLBACK;
    var out_attempts = 0u;
    var can_run = !(rcnt == 0u || rcnt > 48u || depth == 0u || depth > 26u || bkind > 1u);
    if (can_run) {
        for (var i = 0u; i < rcnt; i = i + 1u) {
            let kcf = graphs_in[gid].rooms[i].kind_cat_flags;
            if ((kcf & 0xFFu) == KIND_SHOP && ((kcf >> 12u) & 0xFFu) == 0u) {
                can_run = false; break;
            }
        }
    }
    g_rcnt = 0u;
    if (can_run) {
        g_base_rcnt = rcnt;
        var rng = lcg_from_u64(in_rng);
        var lm_saved = NONE_U32;
        let max_att = select(64u, 1u, single_mode);
        for (var att = 1u; att <= max_att; att = att + 1u) {
            reset_retry_state();
            let built = attempt_build(bkind == BUILDER_KIND_FIGURE_EIGHT, depth, ci, co, &lm_saved, &rng);
            if (g_fb) { g_rcnt = 0u; break; }
            if (built) {
                compact_to_active_order();
                if (g_fb) { g_rcnt = 0u; break; }
                var ec = 0u; var ent = NONE_U32;
                for (var i = 0u; i < g_rcnt; i = i + 1u) {
                    ec = ec + r_conn_len(i);
                    if (r_is_ent(i)) { ent = i; }
                }
                if (g_eov || (ec >> 1u) > 128u) { g_rcnt = 0u; break; }
                if (ent != NONE_U32) { build_distance_map(ent); }
                out_rng = lcg_to_u64(rng);
                out_status = GRAPH_STATUS_OK;
                out_attempts = att;
                break;
            }
            if (single_mode) {
                out_rng = lcg_to_u64(rng);
                out_status = GRAPH_STATUS_BUILD_FAILED;
                out_attempts = 1u;
                break;
            }
        }
        if (out_status == GRAPH_STATUS_NEEDS_CPU_FALLBACK) { g_rcnt = 0u; }
    }
    finalize_export(out_rng, depth, bkind, ci, co, out_status, out_attempts);
}
