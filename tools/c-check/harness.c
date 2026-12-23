/* Plays matches with FooBillard's own C engine and prints every shot and
 * what came of it, for tests/c_match.rs to replay in Rust.
 * GNU General Public License version 2, as FooBillard. */
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "billard.h"
#include "billmove.h"
#include "aiplayer.h"
#include "evaluate_move.h"

/* what the engine files expect from the rest of the program */
VMfloat options_table_size = 2.1336;
int options_jump_shots = 1, options_maxp_carambol = 10, options_status_text = 0;
char *localeText[1000];
textObj *textObj_new(char *t, char *f, int h) { (void)t; (void)f; (void)h; return 0; }
void textObj_setText(textObj *o, char *s) { (void)o; (void)s; }
void textObj_draw(textObj *o) { (void)o; }
int utf8count(char *s) { (void)s; return 0; }
void glPushMatrix(void) {}
void glPopMatrix(void) {}
void glTranslatef(float a, float b, float c) { (void)a; (void)b; (void)c; }
void glScalef(float a, float b, float c) { (void)a; (void)b; (void)c; }

static BallsType balls;
static BordersType walls;
static struct Player player[2];

static void hex(double d) { uint64_t u; memcpy(&u, &d, 8); printf(" %016llx", (unsigned long long)u); }
static void vec(VMvect p) { hex(p.x); hex(p.y); hex(p.z); }
static double r01(void) { return rand() / (double)RAND_MAX; }

/* in_table_region and ball_free_place of billard3d.c */
static int in_table(double x, double y)
{
    return !(x > (TABLE_W-BALL_D)/2.0 || x < -(TABLE_W-BALL_D)/2.0 || y > (TABLE_L-BALL_D)/2.0 || y < -(TABLE_L-BALL_D)/2.0);
}
static void free_place(int ind)
{
    double x0 = balls.ball[ind].r.x, y0 = balls.ball[ind].r.y, x, y, r, phi = 0.0;
    int i, ok;
    do {
        ok = 1;
        r = floor(phi/2.0/M_PI)*0.01;
        x = x0+r*cos(phi);
        y = y0+r*sin(phi);
        if (!in_table(x, y)) ok = 0;
        for (i = 0; i < balls.nr; i++) if (i != ind && balls.ball[i].in_game)
            if (vec_abs(vec_diff(vec_xyz(x, y, 0), balls.ball[i].r)) < (balls.ball[ind].d+balls.ball[i].d)/2.0) { ok = 0; break; }
        phi += 0.01;
    } while (!ok);
    balls.ball[ind].r.x = x;
    balls.ball[ind].r.y = y;
}

int main(int argc, char **argv)
{
    int kind = atoi(argv[1]), shots = atoi(argv[3]), turn = 0, view = 0, i, s;
    (void)argc;
    srand(atoi(argv[2]));
    options_table_size = atof(argv[4]);
    for (i = 0; i < 1000; i++) localeText[i] = "";
    void (*scene[])(BallsType *) = { create_8ball_scene, create_9ball_scene, create_carambol_scene, create_snooker_scene };
    void (*judge[])(struct Player *, int *, BallsType *, int *) = { evaluate_last_move_8ball, evaluate_last_move_9ball, evaluate_last_move_carambol, evaluate_last_move_snooker };
    VMvect (*aim[])(BallsType *, BordersType *, struct Player *) = { ai_get_stroke_dir_8ball, ai_get_stroke_dir_9ball, ai_get_stroke_dir_carambol, ai_get_stroke_dir_snooker };
    scene[kind](&balls);
    if (kind == GAME_CARAMBOL) create_0hole_walls(&walls); else create_6hole_walls(&walls);
    for (i = 0; i < 2; i++) player[i].snooker_on_red = 1;
    player[1].cue_ball = kind == GAME_CARAMBOL;
    player[0].place_cue_ball = kind != GAME_CARAMBOL;
    ai_set_err(0.0);
    printf("G %d %.17g\n", kind, (double)options_table_size);
    for (i = 0; i < balls.nr; i++) { printf("B %d", balls.ball[i].nr); vec(balls.ball[i].r); printf("\n"); }
    BM_reset_move_info();
    for (s = 0; s < shots && !player[0].winner && !player[1].winner; s++) {
        BallType *cue = &balls.ball[player[turn].cue_ball];
        VMvect d = aim[kind](&balls, &walls, &player[turn]), dir, nx, ny, hit;
        printf("A"); vec(d); printf("\n");
        double z = atan2(d.x, d.y), x = -87.0*M_PI/180.0, power = 0.7, px = 0, py = 0;
        if (r01() < 0.3) { z = r01()*2.0*M_PI; power = 0.05+0.95*r01(); }
        if (r01() < 0.3) { px = (r01()-0.5)*0.03; py = (r01()-0.5)*0.03; }
        if (r01() < 0.05) x = -(40.0+40.0*r01())*M_PI/180.0;
        /* queue_shot of billard3d.c */
        dir = vec_xyz(sin(z)*sin(x), cos(z)*sin(x), cos(x));
        nx = vec_unit(vec_cross(vec_ez(), dir));
        ny = vec_unit(vec_cross(nx, dir));
        hit = vec_add(vec_scale(nx, px), vec_scale(ny, py));
        cue->v = vec_scale(dir, -7.0*power);
        if (vec_abssq(hit) == 0.0) cue->w = vec_xyz(0, 0, 0);
        else cue->w = vec_scale(vec_cross(dir, hit), 2.0*3.0*7.0*power/cue->d/cue->d);
        printf("S"); hex(z); hex(x); hex(power); hex(px); hex(py); vec(cue->v); vec(cue->w); printf("\n");
        int steps = 0;
        while (proceed_dt(&balls, &walls, 0.01, player)) { steps++; BM_clearpath(&balls.ball[0]); for (i = 0; i < balls.nr; i++) BM_clearpath(&balls.ball[i]); }
        judge[kind](player, &turn, &balls, &view);
        for (i = 0; i < balls.nr; i++) if (balls.ball[i].in_game) free_place(i);
        for (i = 0; i < balls.nr; i++) { printf("P %d %d", balls.ball[i].nr, balls.ball[i].in_game); vec(balls.ball[i].r); printf("\n"); }
        printf("M %d %d", steps, turn);
        for (i = 0; i < 2; i++) printf(" %d %d %d %d", player[i].score, player[i].half_full, player[i].place_cue_ball, player[i].winner);
        printf(" %d\n", player[turn].snooker_on_red ? 0 : player[turn].snooker_next_color);
    }
    return 0;
}
