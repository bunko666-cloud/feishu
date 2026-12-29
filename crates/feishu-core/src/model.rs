use crate::fixed::Fixed;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ── Module 1: Cash Flow & Liquidity ──

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CashflowWeekRow {
    pub week: usize,
    pub opening_cash: Fixed,
    pub inflow: Fixed,
    pub outflow: Fixed,
    pub net_flow: Fixed,
    pub closing_cash: Fixed,
    pub below_buffer: bool,
    pub shortfall: Fixed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cashflow13wOutput {
    pub weeks_count: usize,
    pub opening_cash: Fixed,
    pub min_cash_buffer: Fixed,
    pub total_inflows: Fixed,
    pub total_outflows: Fixed,
    pub net_cash_change: Fixed,
    pub ending_cash: Fixed,
    pub min_closing_cash: Fixed,
    pub min_cash_week: usize,
    pub peak_shortfall: Fixed,
    pub weeks_below_buffer: usize,
    pub cash_conserved: bool,
    pub conservation_residual: Fixed,
    pub schedule: Vec<CashflowWeekRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkingCapitalCccOutput {
    pub period_days: Fixed,
    pub dio_days: Fixed,
    pub dso_days: Fixed,
    pub dpo_days: Fixed,
    pub ccc_days: Fixed,
    pub net_working_capital: Fixed,
    pub cash_released_per_day_revenue: Fixed,
    pub cash_released_per_day_cogs: Fixed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LiquidityRatiosOutput {
    pub current_ratio: Fixed,
    pub quick_ratio: Fixed,
    pub cash_ratio: Fixed,
    pub liquid_cash: Fixed,
    pub net_working_capital: Fixed,
    pub cash_runway_days: Option<Fixed>,
}

// ── Module 2: Cash Pooling & Intercompany Netting ──

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoolAccountInput {
    pub account: String,
    pub balance: Fixed,
    #[serde(default)]
    pub entity: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ZbaAccountRow {
    pub account: String,
    pub is_master: bool,
    pub opening_balance: Fixed,
    pub sweep_in: Fixed,
    pub sweep_out: Fixed,
    pub ending_balance: Fixed,
    pub intercompany_position: Fixed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CashPoolZbaOutput {
    pub master_account: String,
    pub target_balance: Fixed,
    pub total_opening_cash: Fixed,
    pub total_ending_cash: Fixed,
    pub total_swept_in: Fixed,
    pub total_swept_out: Fixed,
    pub master_ending_balance: Fixed,
    pub cash_conserved: bool,
    pub conservation_residual: Fixed,
    pub accounts: Vec<ZbaAccountRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IntercompanyInvoiceInput {
    pub from: String,
    pub to: String,
    pub amount: Fixed,
    pub currency: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NettingEntityPosition {
    pub entity: String,
    pub gross_receivable_base: Fixed,
    pub gross_payable_base: Fixed,
    pub net_position_base: Fixed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NettingSettlement {
    pub from: String,
    pub to: String,
    pub amount_base: Fixed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IntercompanyNettingOutput {
    pub base_currency: String,
    pub gross_transfers_count: usize,
    pub net_transfers_count: usize,
    pub transfers_saved: usize,
    pub gross_volume_base: Fixed,
    pub net_volume_base: Fixed,
    pub volume_saved_base: Fixed,
    pub netting_efficiency_pct: Fixed,
    pub total_net_payables_base: Fixed,
    pub total_net_receivables_base: Fixed,
    pub netting_conserved: bool,
    pub conservation_residual: Fixed,
    pub entity_positions: Vec<NettingEntityPosition>,
    pub settlements: Vec<NettingSettlement>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotionalBalanceInput {
    pub entity: String,
    pub balance: Fixed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotionalEntityRow {
    pub entity: String,
    pub balance: Fixed,
    pub standalone_interest: Fixed,
    pub allocated_benefit: Fixed,
    pub net_effective_interest: Fixed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotionalPoolInterestOutput {
    pub days: Fixed,
    pub pool_net_balance: Fixed,
    pub standalone_net_interest: Fixed,
    pub pool_net_interest: Fixed,
    pub total_interest_benefit: Fixed,
    pub allocated_benefit_sum: Fixed,
    pub allocation_conserved: bool,
    pub allocation_residual: Fixed,
    pub entities: Vec<NotionalEntityRow>,
}

// ── Module 3: FX Exposure, Forward PV, IFRS 9 Hedge Effectiveness & Stress VaR ──

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FxPositionInput {
    pub currency: String,
    pub amount: Fixed,
    #[serde(alias = "type")]
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FxCurrencyExposureRow {
    pub currency: String,
    pub spot_rate: Fixed,
    pub long_orig: Fixed,
    pub short_orig: Fixed,
    pub net_orig: Fixed,
    pub hedge_orig: Fixed,
    pub unhedged_orig: Fixed,
    pub net_base: Fixed,
    pub hedge_base: Fixed,
    pub unhedged_base: Fixed,
    pub hedge_ratio_pct: Fixed,
    pub concentration_pct: Fixed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FxExposureMatrixOutput {
    pub base_currency: String,
    pub total_net_base: Fixed,
    pub total_hedge_base: Fixed,
    pub total_unhedged_base: Fixed,
    pub total_gross_unhedged_base: Fixed,
    pub overall_hedge_ratio_pct: Fixed,
    pub currencies: Vec<FxCurrencyExposureRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FxForwardPvOutput {
    pub direction: String,
    pub notional: Fixed,
    pub spot_rate: Fixed,
    pub contract_forward_rate: Fixed,
    pub theoretical_forward_rate: Fixed,
    pub swap_points: Fixed,
    pub discount_factor_domestic: Fixed,
    pub mtm_pv_domestic: Fixed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HedgeEffectivenessOutput {
    pub periods_count: usize,
    pub cumulative_hedged_change: Fixed,
    pub cumulative_hedging_change: Fixed,
    pub cumulative_offset_ratio: Fixed,
    pub cumulative_offset_pct: Fixed,
    pub is_effective_80_125: bool,
    pub effective_portion_oci: Fixed,
    pub ineffective_portion_pnl: Fixed,
    pub conserved: bool,
    pub conservation_residual: Fixed,
    pub regression_slope: Option<Fixed>,
    pub r_squared: Option<Fixed>,
    pub period_ratios: Vec<Option<Fixed>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FxShockScenarioInput {
    pub name: String,
    pub shocks: BTreeMap<String, Fixed>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FxStressScenarioRow {
    pub name: String,
    pub total_pnl_base: Fixed,
    pub by_currency_pnl: BTreeMap<String, Fixed>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FxStressVarOutput {
    pub scenarios_count: usize,
    pub worst_scenario: String,
    pub worst_pnl_base: Fixed,
    pub best_scenario: String,
    pub best_pnl_base: Fixed,
    pub average_pnl_base: Fixed,
    pub scenarios: Vec<FxStressScenarioRow>,
}

// ── Module 4: Bonds & Revolving Credit ──

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BondPricingOutput {
    pub face_value: Fixed,
    pub coupon_rate: Fixed,
    pub ytm: Fixed,
    pub periods: i32,
    pub freq: i32,
    pub clean_price: Fixed,
    pub price_pct_of_par: Fixed,
    pub current_yield: Fixed,
    pub macaulay_duration_years: Fixed,
    pub modified_duration_years: Fixed,
    pub convexity_years2: Fixed,
    pub dv01: Fixed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BondYtmOutput {
    pub face_value: Fixed,
    pub coupon_rate: Fixed,
    pub market_price: Fixed,
    pub periods: i32,
    pub freq: i32,
    pub ytm: Fixed,
    pub ytm_pct: Fixed,
    pub iterations: usize,
    pub pricing_residual: Fixed,
    pub converged: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevolverDrawInput {
    pub days: i64,
    pub drawn: Fixed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevolverSegmentRow {
    pub segment: usize,
    pub days: i64,
    pub drawn: Fixed,
    pub undrawn: Fixed,
    pub interest: Fixed,
    pub commitment_fee: Fixed,
    pub segment_cost: Fixed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevolverCostOutput {
    pub credit_limit: Fixed,
    pub day_count: i32,
    pub total_days: i64,
    pub weighted_avg_drawn: Fixed,
    pub utilization_pct: Fixed,
    pub total_interest: Fixed,
    pub total_commitment_fee: Fixed,
    pub total_cost: Fixed,
    pub all_in_annualized_rate: Fixed,
    pub segments: Vec<RevolverSegmentRow>,
}

// ── Module 5: IFRS 16 Lease Accounting ──

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ifrs16PeriodRow {
    pub period: i32,
    pub opening_liability: Fixed,
    pub payment: Fixed,
    pub interest_expense: Fixed,
    pub principal_reduction: Fixed,
    pub closing_liability: Fixed,
    pub rou_depreciation: Fixed,
    pub closing_rou: Fixed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ifrs16ScheduleOutput {
    pub payment: Fixed,
    pub periods: i32,
    pub discount_rate: Fixed,
    pub payment_timing: String,
    pub initial_lease_liability: Fixed,
    pub initial_rou_asset: Fixed,
    pub total_payments: Fixed,
    pub total_interest: Fixed,
    pub total_principal: Fixed,
    pub total_depreciation: Fixed,
    pub ending_liability: Fixed,
    pub ending_rou: Fixed,
    pub liability_conserved: bool,
    pub rou_conserved: bool,
    pub schedule: Vec<Ifrs16PeriodRow>,
}
