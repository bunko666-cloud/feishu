use feishu_core::{
    debt::{bond_pricing, bond_ytm, revolver_cost},
    error::FsError,
    fixed::Fixed,
    fx::{fx_exposure_matrix, fx_forward_pv, fx_stress_var, hedge_effectiveness},
    lease::ifrs16_schedule,
    liquidity::{cashflow_13w, liquidity_ratios, working_capital_ccc},
    model::{
        FxPositionInput, FxShockScenarioInput, IntercompanyInvoiceInput, NotionalBalanceInput,
        PoolAccountInput, RevolverDrawInput,
    },
    pooling::{cash_pool_zba, intercompany_netting, notional_pool_interest},
    VERSION,
};
use pgrx::prelude::*;
use pgrx::{AnyNumeric, JsonB};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::collections::BTreeMap;

::pgrx::pg_module_magic!();

#[inline]
fn invalid_param(fn_name: &str, msg: impl std::fmt::Display) -> ! {
    ereport!(
        PgLogLevel::ERROR,
        PgSqlErrorCode::ERRCODE_INVALID_PARAMETER_VALUE,
        format!("{}: {}", fn_name, msg)
    );
    unreachable!()
}

fn parse_json<T: DeserializeOwned>(fn_name: &str, label: &str, val: JsonB) -> T {
    serde_json::from_value(val.0)
        .unwrap_or_else(|e| invalid_param(fn_name, format!("invalid {} JSON: {}", label, e)))
}

fn to_jsonb<T: Serialize>(fn_name: &str, res: Result<T, FsError>) -> JsonB {
    let ok = res.unwrap_or_else(|e| invalid_param(fn_name, e));
    JsonB(
        serde_json::to_value(ok)
            .unwrap_or_else(|e| invalid_param(fn_name, format!("serialization error: {}", e))),
    )
}

fn numeric_to_fixed(fn_name: &str, label: &str, n: AnyNumeric) -> Fixed {
    let s = n.to_string();
    Fixed::parse_str(&s).unwrap_or_else(|e| {
        invalid_param(fn_name, format!("invalid {} numeric '{}': {}", label, s, e))
    })
}

// ── Version ──

#[pg_extern(immutable, parallel_safe, strict)]
fn fs_version() -> &'static str {
    VERSION
}

// ── Module 1: 13-Week Cash Flow & Working Capital Liquidity ──

#[pg_extern(immutable, parallel_safe, strict)]
fn fs_cashflow_13w(
    opening_cash: AnyNumeric,
    inflows_json: JsonB,
    outflows_json: JsonB,
    min_cash_buffer: AnyNumeric,
) -> JsonB {
    let open = numeric_to_fixed("fs_cashflow_13w", "opening_cash", opening_cash);
    let inflows: Vec<Fixed> = parse_json("fs_cashflow_13w", "inflows_json", inflows_json);
    let outflows: Vec<Fixed> = parse_json("fs_cashflow_13w", "outflows_json", outflows_json);
    let buf = numeric_to_fixed("fs_cashflow_13w", "min_cash_buffer", min_cash_buffer);
    to_jsonb("fs_cashflow_13w", cashflow_13w(open, &inflows, &outflows, buf))
}

#[pg_extern(immutable, parallel_safe, strict)]
fn fs_working_capital_ccc(
    inventory: AnyNumeric,
    ar: AnyNumeric,
    ap: AnyNumeric,
    cogs: AnyNumeric,
    revenue: AnyNumeric,
    period_days: AnyNumeric,
) -> JsonB {
    let inv = numeric_to_fixed("fs_working_capital_ccc", "inventory", inventory);
    let ar_f = numeric_to_fixed("fs_working_capital_ccc", "ar", ar);
    let ap_f = numeric_to_fixed("fs_working_capital_ccc", "ap", ap);
    let cogs_f = numeric_to_fixed("fs_working_capital_ccc", "cogs", cogs);
    let rev_f = numeric_to_fixed("fs_working_capital_ccc", "revenue", revenue);
    let days_f = numeric_to_fixed("fs_working_capital_ccc", "period_days", period_days);
    to_jsonb(
        "fs_working_capital_ccc",
        working_capital_ccc(inv, ar_f, ap_f, cogs_f, rev_f, days_f),
    )
}

#[pg_extern(immutable, parallel_safe, strict)]
fn fs_liquidity_ratios(
    cash: AnyNumeric,
    marketable_sec: AnyNumeric,
    ar: AnyNumeric,
    current_assets: AnyNumeric,
    current_liabilities: AnyNumeric,
    daily_burn: AnyNumeric,
) -> JsonB {
    let c = numeric_to_fixed("fs_liquidity_ratios", "cash", cash);
    let ms = numeric_to_fixed("fs_liquidity_ratios", "marketable_sec", marketable_sec);
    let ar_f = numeric_to_fixed("fs_liquidity_ratios", "ar", ar);
    let ca = numeric_to_fixed("fs_liquidity_ratios", "current_assets", current_assets);
    let cl = numeric_to_fixed("fs_liquidity_ratios", "current_liabilities", current_liabilities);
    let burn = numeric_to_fixed("fs_liquidity_ratios", "daily_burn", daily_burn);
    to_jsonb(
        "fs_liquidity_ratios",
        liquidity_ratios(c, ms, ar_f, ca, cl, burn),
    )
}

// ── Module 2: Cash Pooling & Intercompany Netting ──

#[pg_extern(immutable, parallel_safe, strict)]
fn fs_cash_pool_zba(
    accounts_json: JsonB,
    master_account: &str,
    target_balance: AnyNumeric,
) -> JsonB {
    let accts: Vec<PoolAccountInput> = parse_json("fs_cash_pool_zba", "accounts_json", accounts_json);
    let target = numeric_to_fixed("fs_cash_pool_zba", "target_balance", target_balance);
    to_jsonb("fs_cash_pool_zba", cash_pool_zba(&accts, master_account, target))
}

#[pg_extern(immutable, parallel_safe, strict)]
fn fs_intercompany_netting(
    invoices_json: JsonB,
    fx_rates_json: JsonB,
    base_currency: &str,
) -> JsonB {
    let invs: Vec<IntercompanyInvoiceInput> =
        parse_json("fs_intercompany_netting", "invoices_json", invoices_json);
    let rates: BTreeMap<String, Fixed> =
        parse_json("fs_intercompany_netting", "fx_rates_json", fx_rates_json);
    to_jsonb(
        "fs_intercompany_netting",
        intercompany_netting(&invs, &rates, base_currency),
    )
}

#[pg_extern(immutable, parallel_safe, strict)]
fn fs_notional_pool_interest(
    balances_json: JsonB,
    credit_rate: AnyNumeric,
    debit_rate: AnyNumeric,
    pool_credit_rate: AnyNumeric,
    pool_debit_rate: AnyNumeric,
    days: AnyNumeric,
) -> JsonB {
    let bals: Vec<NotionalBalanceInput> =
        parse_json("fs_notional_pool_interest", "balances_json", balances_json);
    let cr = numeric_to_fixed("fs_notional_pool_interest", "credit_rate", credit_rate);
    let dr = numeric_to_fixed("fs_notional_pool_interest", "debit_rate", debit_rate);
    let pcr = numeric_to_fixed("fs_notional_pool_interest", "pool_credit_rate", pool_credit_rate);
    let pdr = numeric_to_fixed("fs_notional_pool_interest", "pool_debit_rate", pool_debit_rate);
    let d = numeric_to_fixed("fs_notional_pool_interest", "days", days);
    to_jsonb(
        "fs_notional_pool_interest",
        notional_pool_interest(&bals, cr, dr, pcr, pdr, d),
    )
}

// ── Module 3: FX Exposure, Forward PV, IFRS 9 Hedge Effectiveness & Stress VaR ──

#[pg_extern(immutable, parallel_safe, strict)]
fn fs_fx_exposure_matrix(
    positions_json: JsonB,
    spot_rates_json: JsonB,
    base_currency: &str,
) -> JsonB {
    let pos: Vec<FxPositionInput> =
        parse_json("fs_fx_exposure_matrix", "positions_json", positions_json);
    let rates: BTreeMap<String, Fixed> =
        parse_json("fs_fx_exposure_matrix", "spot_rates_json", spot_rates_json);
    to_jsonb(
        "fs_fx_exposure_matrix",
        fx_exposure_matrix(&pos, &rates, base_currency),
    )
}

#[pg_extern(immutable, parallel_safe, strict)]
fn fs_fx_forward_pv(
    notional: AnyNumeric,
    spot_rate: AnyNumeric,
    forward_rate: AnyNumeric,
    domestic_rate: AnyNumeric,
    foreign_rate: AnyNumeric,
    tenor_days: AnyNumeric,
    direction: &str,
) -> JsonB {
    let not_f = numeric_to_fixed("fs_fx_forward_pv", "notional", notional);
    let spot_f = numeric_to_fixed("fs_fx_forward_pv", "spot_rate", spot_rate);
    let fwd_f = numeric_to_fixed("fs_fx_forward_pv", "forward_rate", forward_rate);
    let r_dom = numeric_to_fixed("fs_fx_forward_pv", "domestic_rate", domestic_rate);
    let r_for = numeric_to_fixed("fs_fx_forward_pv", "foreign_rate", foreign_rate);
    let days_f = numeric_to_fixed("fs_fx_forward_pv", "tenor_days", tenor_days);
    to_jsonb(
        "fs_fx_forward_pv",
        fx_forward_pv(not_f, spot_f, fwd_f, r_dom, r_for, days_f, direction),
    )
}

#[pg_extern(immutable, parallel_safe, strict)]
fn fs_hedge_effectiveness(hedged_changes_json: JsonB, hedging_changes_json: JsonB) -> JsonB {
    let hedged: Vec<Fixed> =
        parse_json("fs_hedge_effectiveness", "hedged_changes_json", hedged_changes_json);
    let hedging: Vec<Fixed> =
        parse_json("fs_hedge_effectiveness", "hedging_changes_json", hedging_changes_json);
    to_jsonb(
        "fs_hedge_effectiveness",
        hedge_effectiveness(&hedged, &hedging),
    )
}

#[pg_extern(immutable, parallel_safe, strict)]
fn fs_fx_stress_var(exposures_json: JsonB, shocks_json: JsonB) -> JsonB {
    let exp: BTreeMap<String, Fixed> =
        parse_json("fs_fx_stress_var", "exposures_json", exposures_json);
    let shocks: Vec<FxShockScenarioInput> =
        parse_json("fs_fx_stress_var", "shocks_json", shocks_json);
    to_jsonb("fs_fx_stress_var", fx_stress_var(&exp, &shocks))
}

// ── Module 4: Bonds & Revolving Credit ──

#[pg_extern(immutable, parallel_safe, strict)]
fn fs_bond_pricing(
    face_value: AnyNumeric,
    coupon_rate: AnyNumeric,
    ytm: AnyNumeric,
    periods: i32,
    freq: i32,
) -> JsonB {
    let fv = numeric_to_fixed("fs_bond_pricing", "face_value", face_value);
    let cr = numeric_to_fixed("fs_bond_pricing", "coupon_rate", coupon_rate);
    let y = numeric_to_fixed("fs_bond_pricing", "ytm", ytm);
    to_jsonb("fs_bond_pricing", bond_pricing(fv, cr, y, periods, freq))
}

#[pg_extern(immutable, parallel_safe, strict)]
fn fs_bond_ytm(
    face_value: AnyNumeric,
    coupon_rate: AnyNumeric,
    market_price: AnyNumeric,
    periods: i32,
    freq: i32,
) -> JsonB {
    let fv = numeric_to_fixed("fs_bond_ytm", "face_value", face_value);
    let cr = numeric_to_fixed("fs_bond_ytm", "coupon_rate", coupon_rate);
    let mp = numeric_to_fixed("fs_bond_ytm", "market_price", market_price);
    to_jsonb("fs_bond_ytm", bond_ytm(fv, cr, mp, periods, freq))
}

#[pg_extern(immutable, parallel_safe, strict)]
fn fs_revolver_cost(
    credit_limit: AnyNumeric,
    draws_json: JsonB,
    base_rate: AnyNumeric,
    spread: AnyNumeric,
    commitment_fee_rate: AnyNumeric,
    day_count: i32,
) -> JsonB {
    let lim = numeric_to_fixed("fs_revolver_cost", "credit_limit", credit_limit);
    let draws: Vec<RevolverDrawInput> = parse_json("fs_revolver_cost", "draws_json", draws_json);
    let br = numeric_to_fixed("fs_revolver_cost", "base_rate", base_rate);
    let sp = numeric_to_fixed("fs_revolver_cost", "spread", spread);
    let cf = numeric_to_fixed(
        "fs_revolver_cost",
        "commitment_fee_rate",
        commitment_fee_rate,
    );
    to_jsonb(
        "fs_revolver_cost",
        revolver_cost(lim, &draws, br, sp, cf, day_count),
    )
}

// ── Module 5: IFRS 16 Lease Accounting ──

#[pg_extern(immutable, parallel_safe, strict)]
fn fs_ifrs16_schedule(
    payment: AnyNumeric,
    periods: i32,
    discount_rate: AnyNumeric,
    initial_direct_cost: AnyNumeric,
    lease_incentive: AnyNumeric,
    payment_timing: &str,
) -> JsonB {
    let pay = numeric_to_fixed("fs_ifrs16_schedule", "payment", payment);
    let dr = numeric_to_fixed("fs_ifrs16_schedule", "discount_rate", discount_rate);
    let idc = numeric_to_fixed(
        "fs_ifrs16_schedule",
        "initial_direct_cost",
        initial_direct_cost,
    );
    let inc = numeric_to_fixed("fs_ifrs16_schedule", "lease_incentive", lease_incentive);
    to_jsonb(
        "fs_ifrs16_schedule",
        ifrs16_schedule(pay, periods, dr, idc, inc, payment_timing),
    )
}
