// Plays one complete shoe per invocation. Integer arithmetic only, so every GPU gives the same
// statistics for the same seed.
//
// The shoe is kept as the number of undealt cards of each value. Drawing a card at random from
// those counts is equivalent to dealing from a shuffled shoe and needs no per-card memory.

const WORKGROUP_SIZE: u32 = 64u;

// Params.flags
const EUROPEAN: u32 = 1u;
const DEALER_HITS_SOFT_17: u32 = 2u;
const DOUBLE_AFTER_SPLIT: u32 = 4u;
const RESPLIT_ACES: u32 = 8u;
const HIT_SPLIT_ACES: u32 = 16u;
const LATE_SURRENDER: u32 = 32u;

// Rows of the strategy charts: 22 totals each.
const HARD: u32 = 0u;
const SOFT: u32 = 22u;
const PAIR: u32 = 44u;

// Chart codes, in the order of StrategyAction.
const CODE_H: u32 = 0u;
const CODE_S: u32 = 1u;
const CODE_P: u32 = 2u;
const CODE_DH: u32 = 3u;
const CODE_DS: u32 = 4u;
const CODE_RH: u32 = 5u;
const CODE_RS: u32 = 6u;
const CODE_RP: u32 = 7u;

const STAND: u32 = 0u;
const HIT: u32 = 1u;
const DOUBLE: u32 = 2u;
const SPLIT: u32 = 3u;
const SURRENDER: u32 = 4u;

const ACE: u32 = 11u;
const MAX_HANDS: u32 = 4u;

// Finished hands are stored as their total plus these flags.
const TOTAL_MASK: u32 = 31u;
const DOUBLED: u32 = 32u;
const SURRENDERED: u32 = 64u;

// Counters: run totals, then one block per true count from -BIN_OFFSET to BIN_OFFSET.
const SHOES: u32 = 0u;
const SURRENDERS: u32 = 1u;
const DOUBLES: u32 = 2u;
const SPLITS: u32 = 3u;
const SQUARES_LOW: u32 = 4u;
const SQUARES_HIGH: u32 = 5u;
const BINS: u32 = 6u;
const BIN_ROUNDS: u32 = 0u;
const BIN_WINS: u32 = 1u;
const BIN_LOSSES: u32 = 2u;
const BIN_PUSHES: u32 = 3u;
const BIN_BLACKJACKS: u32 = 4u;
const BIN_NET: u32 = 5u;
const BIN_SIZE: u32 = 6u;
const BIN_OFFSET: i32 = 52;
const COUNTERS: u32 = 636u; // BINS + BIN_SIZE * (2 * BIN_OFFSET + 1)

struct Params {
    seed: vec2<u32>,
    first_shoe: vec2<u32>,
    shoe_count: u32,
    deck_count: u32,
    // The shoe ends after the round that leaves fewer cards than this.
    cut: u32,
    flags: u32,
    // One word per chart row, 3 bits per upcard from 2 to ace.
    charts: array<vec4<u32>, 17>,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read_write> results: array<atomic<u32>, COUNTERS>;

// Counters of this workgroup, added to `results` once every shoe is played.
var<workgroup> tally: array<atomic<u32>, COUNTERS>;

// Card counts, one byte per value (up to 6 decks fit): x = 2, 3, 4, 5; y = 6, 7, 8, 9; z = ace, ten.
var<private> undealt: vec3<u32>;
var<private> undealt_count: u32;
// Cards dealt since the round started.
var<private> in_play: vec3<u32>;
var<private> running_count: i32;
var<private> rng: vec4<u32>;

var<private> surrenders: u32;
var<private> doubles: u32;
var<private> splits: u32;
// Sum of squared net wins, in quarter units.
var<private> squares: u32;

fn rule(flag: u32) -> bool {
    return (params.flags & flag) != 0u;
}

// ---------------------------------------------------------------------------
// Random numbers
// ---------------------------------------------------------------------------

// High word of a 32 x 32 bit product.
fn mul_high(a: u32, b: u32) -> u32 {
    let a_low = a & 0xffffu;
    let a_high = a >> 16u;
    let b_low = b & 0xffffu;
    let b_high = b >> 16u;
    let low_high = a_low * b_high;
    let high_low = a_high * b_low;
    let middle = ((a_low * b_low) >> 16u) + (low_high & 0xffffu) + (high_low & 0xffffu);
    return a_high * b_high + (low_high >> 16u) + (high_low >> 16u) + (middle >> 16u);
}

// One Philox4x32-10 block: distinct shoes get distinct, unrelated generator states.
fn seed_rng(shoe: vec2<u32>) {
    var counter = vec4<u32>(shoe, 0u, 0u);
    var key = params.seed;
    for (var round = 0u; round < 10u; round++) {
        let high0 = mul_high(0xd2511f53u, counter.x);
        let low0 = 0xd2511f53u * counter.x;
        let high1 = mul_high(0xcd9e8d57u, counter.z);
        let low1 = 0xcd9e8d57u * counter.z;
        counter = vec4<u32>(high1 ^ counter.y ^ key.x, low1, high0 ^ counter.w ^ key.y, low0);
        key += vec2<u32>(0x9e3779b9u, 0xbb67ae85u);
    }
    rng = counter;
}

// xoshiro128++
fn next_random() -> u32 {
    let sum = rng.x + rng.w;
    let result = ((sum << 7u) | (sum >> 25u)) + rng.x;
    let shifted = rng.y << 9u;
    rng.z ^= rng.x;
    rng.w ^= rng.y;
    rng.y ^= rng.z;
    rng.x ^= rng.w;
    rng.z ^= shifted;
    rng.w = (rng.w << 11u) | (rng.w >> 21u);
    return result;
}

// floor(random * limit / 2^32) for a limit below 2^16.
fn random_below(limit: u32) -> u32 {
    let random = next_random();
    return ((random >> 16u) * limit + (((random & 0xffffu) * limit) >> 16u)) >> 16u;
}

// ---------------------------------------------------------------------------
// The shoe
// ---------------------------------------------------------------------------

// Number of cards in each of the three groups.
fn group_sizes(cards: vec3<u32>) -> vec3<u32> {
    return (cards * 0x01010101u) >> vec3<u32>(24u);
}

fn full_shoe() -> vec3<u32> {
    return vec3<u32>(0x04040404u, 0x04040404u, 0x00001004u) * params.deck_count;
}

fn new_shoe() {
    undealt = full_shoe();
    undealt_count = params.deck_count * 52u;
    running_count = 0;
}

// The shoe ran out during a round: shuffles the discards and recounts the cards in play.
fn reshuffle_discards() {
    let sizes = group_sizes(in_play);
    undealt = full_shoe() - in_play;
    undealt_count = params.deck_count * 52u - (sizes.x + sizes.y + sizes.z);
    running_count = i32(sizes.x + (in_play.y & 0xffu)) - i32(sizes.z);
}

// Deals and counts one card. Returns its value, 11 for an ace.
fn draw() -> u32 {
    if undealt_count == 0u {
        reshuffle_discards();
    }
    var index = random_below(undealt_count);
    undealt_count--;

    // Byte n of a prefix holds the number of cards in bytes 0 to n.
    let prefix = undealt * 0x01010101u;
    let sizes = prefix >> vec3<u32>(24u);
    var group = 0u;
    var group_prefix = prefix.x;
    if index >= sizes.x {
        index -= sizes.x;
        group = 1u;
        group_prefix = prefix.y;
        if index >= sizes.y {
            index -= sizes.y;
            group = 2u;
            group_prefix = prefix.z;
        }
    }
    // The card's slot is the number of prefixes not above the index. Bytes stay below 128.
    let slot = countOneBits(((index * 0x01010101u + 0x80808080u) - group_prefix) & 0x80808080u);
    let card = (vec3<u32>(1u) << vec3<u32>(8u * slot)) * vec3<u32>(vec3<u32>(group) == vec3<u32>(0u, 1u, 2u));
    undealt -= card;
    in_play += card;

    if group == 2u {
        running_count--;
        return ACE - slot;
    }
    if group == 0u || slot == 0u {
        running_count++;
    }
    return 2u + 4u * group + slot;
}

// Running count / decks remaining (at least half a deck), floored.
fn true_count() -> i32 {
    let scaled = running_count * 52;
    let cards = i32(max(undealt_count, 26u));
    if scaled >= 0 {
        return scaled / cards;
    }
    return -((cards - 1 - scaled) / cards);
}

// ---------------------------------------------------------------------------
// Play
// ---------------------------------------------------------------------------

struct Hand {
    total: u32,
    soft: bool,
}

fn add_card(hand: Hand, card: u32) -> Hand {
    var total = hand.total + card;
    var soft = hand.soft;
    if card == ACE {
        if total > 21u {
            total -= 10u;
        } else {
            soft = true;
        }
    }
    if total > 21u && soft {
        total -= 10u;
        soft = false;
    }
    return Hand(total, soft);
}

fn two_cards(first: u32, second: u32) -> Hand {
    return add_card(Hand(first, first == ACE), second);
}

fn chart_code(row: u32, up_card: u32) -> u32 {
    return (params.charts[row >> 2u][row & 3u] >> (3u * (up_card - 2u))) & 7u;
}

fn total_action(hand: Hand, up_card: u32, can_double: bool, can_surrender: bool) -> u32 {
    switch chart_code(select(HARD, SOFT, hand.soft) + hand.total, up_card) {
        case CODE_H: { return HIT; }
        case CODE_DH: { return select(HIT, DOUBLE, can_double); }
        case CODE_DS: { return select(STAND, DOUBLE, can_double); }
        case CODE_RH: { return select(HIT, SURRENDER, can_surrender); }
        case CODE_RS: { return select(STAND, SURRENDER, can_surrender); }
        default: { return STAND; }
    }
}

// Outcomes of a round are counted in one word, 4 bits per kind.
const WIN: u32 = 1u;
const LOSS: u32 = 16u;
const PUSH: u32 = 256u;

fn play_round() {
    in_play = vec3<u32>(0u);
    let bin = BINS + BIN_SIZE * u32(true_count() + BIN_OFFSET);
    let european = rule(EUROPEAN);

    let first = draw();
    let up_card = draw();
    let second = draw();
    let natural = first + second == 21u;
    var dealer = Hand(up_card, up_card == ACE);
    var dealer_natural = false;
    if !european {
        let hole_card = draw();
        dealer_natural = up_card + hole_card == 21u;
        dealer = add_card(dealer, hole_card);
    }

    // Every hand of the round starts with the first card, so a waiting split hand is stored as its
    // second card.
    var hands: array<u32, MAX_HANDS>;
    var hand_count = 1u;
    // A hand not yet busted; a hand whose result depends on the dealer's total.
    var any_alive = natural;
    var any_contested = false;

    if !natural && !dealer_natural {
        var current = 0u;
        var hand = two_cards(first, second);
        var is_pair = first == second;
        var is_initial = true; // two cards
        loop {
            let from_split = hand_count > 1u;
            let can_surrender = is_initial && !from_split && rule(LATE_SURRENDER);
            let can_double = is_initial && (!from_split || rule(DOUBLE_AFTER_SPLIT));
            let split_aces = from_split && first == ACE;

            var action = STAND;
            var decided = split_aces && !rule(HIT_SPLIT_ACES);
            if is_pair {
                let code = chart_code(PAIR + first, up_card);
                if code == CODE_RP && can_surrender {
                    action = SURRENDER;
                    decided = true;
                } else if (code == CODE_P || code == CODE_RP) && hand_count < MAX_HANDS
                    && (!split_aces || rule(RESPLIT_ACES)) {
                    action = SPLIT;
                    decided = true;
                }
            }
            if !decided {
                action = total_action(hand, up_card, can_double, can_surrender);
            }

            var finished = hand.total;
            if action == SPLIT || action == HIT || action == DOUBLE {
                let card = draw();
                if action == SPLIT {
                    splits++;
                    hands[hand_count] = draw();
                    hand_count++;
                    hand = two_cards(first, card);
                    is_pair = first == card;
                    continue;
                }
                hand = add_card(hand, card);
                is_pair = false;
                is_initial = false;
                if action == HIT && hand.total <= 21u {
                    continue;
                }
                finished = hand.total;
                if action == DOUBLE {
                    doubles++;
                    finished |= DOUBLED;
                }
            }

            let alive = hand.total <= 21u;
            any_alive = any_alive || alive;
            if action == SURRENDER {
                surrenders++;
                finished |= SURRENDERED;
            } else {
                any_contested = any_contested || alive;
            }
            hands[current] = finished;
            current++;
            if current >= hand_count {
                break;
            }
            let next = hands[current];
            hand = two_cards(first, next);
            is_pair = first == next;
            is_initial = true;
        }
    }

    if european && any_alive {
        let card = draw();
        dealer_natural = up_card + card == 21u;
        dealer = add_card(dealer, card);
    }
    if any_contested && !dealer_natural {
        while dealer.total < 17u || (dealer.total == 17u && dealer.soft && rule(DEALER_HITS_SOFT_17)) {
            dealer = add_card(dealer, draw());
        }
    }

    // Settle in half units.
    var net = 0;
    var outcomes = 0u;
    if natural {
        if dealer_natural {
            outcomes = PUSH;
        } else {
            outcomes = WIN;
            net = 3;
            atomicAdd(&tally[bin + BIN_BLACKJACKS], 1u);
        }
    } else if dealer_natural && !european {
        outcomes = LOSS;
        net = -2;
    } else {
        for (var i = 0u; i < hand_count; i++) {
            let total = hands[i] & TOTAL_MASK;
            let stake = select(2, 4, (hands[i] & DOUBLED) != 0u);
            if (hands[i] & SURRENDERED) != 0u {
                outcomes += LOSS;
                net -= select(1, 2, dealer_natural);
            } else if total > 21u || dealer_natural || (dealer.total <= 21u && total < dealer.total) {
                outcomes += LOSS;
                net -= stake;
            } else if dealer.total > 21u || total > dealer.total {
                outcomes += WIN;
                net += stake;
            } else {
                outcomes += PUSH;
            }
        }
    }

    squares += u32(net * net);
    atomicAdd(&tally[bin + BIN_ROUNDS], 1u);
    if (outcomes & 15u) != 0u {
        atomicAdd(&tally[bin + BIN_WINS], outcomes & 15u);
    }
    if ((outcomes >> 4u) & 15u) != 0u {
        atomicAdd(&tally[bin + BIN_LOSSES], (outcomes >> 4u) & 15u);
    }
    if (outcomes >> 8u) != 0u {
        atomicAdd(&tally[bin + BIN_PUSHES], outcomes >> 8u);
    }
    if net != 0 {
        atomicAdd(&tally[bin + BIN_NET], bitcast<u32>(net));
    }
}

@compute @workgroup_size(WORKGROUP_SIZE)
fn play_shoes(
    @builtin(global_invocation_id) global_id: vec3<u32>,
    @builtin(local_invocation_index) local_index: u32,
) {
    if global_id.x < params.shoe_count {
        let shoe_low = params.first_shoe.x + global_id.x;
        seed_rng(vec2<u32>(shoe_low, params.first_shoe.y + u32(shoe_low < global_id.x)));
        new_shoe();
        loop {
            play_round();
            if undealt_count < params.cut {
                break;
            }
        }
        atomicAdd(&tally[SHOES], 1u);
        atomicAdd(&tally[SURRENDERS], surrenders);
        atomicAdd(&tally[DOUBLES], doubles);
        atomicAdd(&tally[SPLITS], splits);
        atomicAdd(&tally[SQUARES_LOW], squares);
    }

    workgroupBarrier();

    for (var i = local_index; i < COUNTERS; i += WORKGROUP_SIZE) {
        let value = atomicLoad(&tally[i]);
        if value != 0u {
            let previous = atomicAdd(&results[i], value);
            if i == SQUARES_LOW && previous + value < previous {
                atomicAdd(&results[SQUARES_HIGH], 1u);
            }
        }
    }
}
